//! The Edit panel of the Photo Viewer, in sections that open and close like the Inspector's.
//!
//! Edits live in memory and are drawn on the preview-size copy of the photo until they are saved,
//! which `saved_edits.rs` does. Exporting the photo, from here or any menu, draws them at full size
//! and saves a copy, whether they are saved or not. A saved photo is opened from its original, with
//! all its steps.

use crate::color_profile::ToSrgb;
use crate::disk_cache::{sensor_data, DiskCache, ImageTier, PhotoDescriptor, SensorData};
use crate::model::PhotoItem;
use crate::photo_edit::{neutral, render, Clipping, Edits, Effect, Fix, FixKind, Caption, Frame, FrameStyle, Group, Histogram, Line, Tuning, Pixels, HISTOGRAM_BARS, MOST_STOPS, Values, WARM};
use crate::raw_denoise::{self, CleanRaw, Progress};
use crate::saved_edits::{self, does_nothing, same_picture, step_name, History, Opening, Record, SaveJob, Saved};
use crate::saved_effects::{use_frame, SavedEffect, SavedEffects};
use crate::theme::palette;
use crate::ui::noise_view::{NoiseView, Wanted};
use egui::{Color32, ColorImage, Key, Pos2, Rect, RichText, Rounding, Sense, Stroke, TextureHandle, Ui, Vec2};
use std::path::Path;
use std::sync::{mpsc, Arc, Condvar, Mutex};

pub const PANEL_WIDTH: f32 = 268.0;
pub const UNSAVED: &str = "Your edits are not saved yet";
/// For a photo whose own file is never written to.
pub const KEPT: &str = "PicCraft keeps your edits as you make them";
/// What a RAW is being edited from.
pub const FROM_SENSOR: &str = "Editing the RAW sensor data";
pub const CONVERTING: &str = "Converting to DNG...";
/// For files that can only be edited from their sensor data as a DNG.
pub const EDIT_RAW_DATA: &str = "How to Edit the RAW Data...";
pub const FROM_CAMERA: &str = "Editing the camera's JPEG, not the RAW data";
/// How long nothing has to change before the edits are written down, in seconds.
const KEEP_AFTER: f64 = 0.6;
pub const SAVED: &str = "Your edits are saved";
const SMALL_EDGE: usize = 200;
/// How close to a crop corner or edge counts as on it.
const GRAB: f32 = 12.0;

/// The parts of the panel that open and close, in the order of `SECTIONS`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Basic,
    Light,
    Color,
    Detail,
    Effects,
    Frame,
    Saved,
    History,
}

const COUNT: usize = 8;
const SECTIONS: [(Section, &str); COUNT] = [
    (Section::Basic, "BASIC FIXES"), (Section::Light, "LIGHT"), (Section::Color, "COLOR"),
    (Section::Detail, "DETAIL"), (Section::Effects, "EFFECTS"), (Section::Frame, "FRAME"),
    (Section::Saved, "SAVED EFFECTS"), (Section::History, "HISTORY"),
];
/// Which are open the first time.
const OPEN: [bool; COUNT] = [true, true, false, false, false, false, false, false];

/// Remembers what RAWs start from, until PicCraft closes.
fn start_id() -> egui::Id {
    egui::Id::new("photo_editor_raw_start")
}

/// The widget that chooses this kind of comparison, above the photo.
pub fn compare_id(split: Split) -> egui::Id {
    egui::Id::new(("compare", split as u8))
}

/// The button that closes all sections of the panel.
pub fn close_sections_id() -> egui::Id {
    egui::Id::new("close_edit_sections")
}

/// Room for `compare_icons` beside the other buttons.
pub const COMPARE_WIDTH: f32 = 70.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    None,
    Crop,
    RedEye,
    Retouch,
    /// Choosing where Soft Focus stays sharp.
    Focus,
    /// Drawing along things that should be level or upright.
    Lines,
    /// Clicking something that should be gray.
    Neutral,
    /// Clicking the place to look at in actual size.
    NoiseSpot,
    /// Clicking a colour for a part of the frame.
    FrameColor(FramePart),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FramePart {
    /// The only colour, or the inner frame's.
    Main,
    Outer,
    Text,
}

/// What the panel asks the window to do.
#[derive(Debug, Clone, PartialEq)]
pub enum PanelAction {
    Close,
    /// Save an edited copy with the longest side at most this, or at full size.
    Export(u32),
    Save,
    /// Keep these edits as a virtual version, and leave the photo as it was.
    NewVersion,
    /// Put Picasa's original beside the photo, and go to it.
    RestorePicasas,
}

/// The Saved tab.
struct SaveForm {
    name: String,
    tuning: bool,
    frame: bool,
    effects: NameList,
    frame_name: String,
    frames: NameList,
}

/// The state of a list of saved names.
#[derive(Default)]
struct NameList {
    /// The one waiting for a second click to be deleted.
    deleting: Option<String>,
    message: String,
}

enum Picked {
    Use(usize),
    Delete(String),
}

/// Comparing by drawing the photo as it was on one side of a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Split {
    Off,
    /// The line runs down: before on the left, after on the right.
    Vertical,
    /// The line runs across: before above, after below.
    Horizontal,
}

/// Width over height, or `None` to keep the shape free. `Original` is the photo's own shape.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Shape {
    Free,
    Original,
    Ratio(f32, f32),
}

const SHAPES: [(&str, Shape); 7] = [
    ("Any shape", Shape::Free),
    ("Same as the photo", Shape::Original),
    ("Square", Shape::Ratio(1.0, 1.0)),
    ("4 x 6", Shape::Ratio(6.0, 4.0)),
    ("5 x 7", Shape::Ratio(7.0, 5.0)),
    ("8 x 10", Shape::Ratio(10.0, 8.0)),
    ("16 x 9", Shape::Ratio(16.0, 9.0)),
];

/// The prints a frame can be shaped for, in inches.
const PRINTS: [(&str, Option<[f32; 2]>); 8] = [
    ("Same as the photo", None),
    ("3 x 5", Some([3.0, 5.0])),
    ("3.5 x 5", Some([3.5, 5.0])),
    ("4 x 6", Some([4.0, 6.0])),
    ("5 x 7", Some([5.0, 7.0])),
    ("8 x 10", Some([8.0, 10.0])),
    ("8 x 12", Some([8.0, 12.0])),
    ("16 x 9 screen", Some([9.0, 16.0])),
];

/// What a drag on the crop does.
#[derive(Debug, Clone, Copy)]
enum CropDrag {
    /// The corner that stays, from 0 to 1.
    From([f32; 2]),
    /// One edge: left, top, right, bottom.
    Edge(usize),
    Move { start: [f32; 4], at: [f32; 2] },
    /// The photo moves under a crop that stays in place on screen. `size` is the photo's there.
    Photo { start: [f32; 4], shift: Vec2, at: Pos2, size: Vec2 },
}

/// How much of the cleaned RAW is used at first.
const DENOISE: f32 = 0.6;

/// Denoise RAW at work on its own thread. It stops when this is dropped.
struct Denoising {
    progress: Arc<Progress>,
    result: mpsc::Receiver<Result<Arc<CleanRaw>, String>>,
}

impl Denoising {
    fn start(path: std::path::PathBuf, ctx: egui::Context) -> Self {
        let progress = Arc::new(Progress::default());
        let (tx, result) = mpsc::channel();
        let shared = progress.clone();
        std::thread::spawn(move || {
            let _ = tx.send(raw_denoise::clean(&path, &shared));
            ctx.request_repaint();
        });
        Self { progress, result }
    }
}

impl Drop for Denoising {
    fn drop(&mut self) {
        self.progress.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

struct Shown {
    /// The cleaned RAW is in it.
    clean: bool,
    texture: TextureHandle,
    /// The same picture, to pick colours from.
    image: Arc<ColorImage>,
    edits: Edits,
    inner: [f32; 4],
    histogram: Histogram,
}

/// The picture to draw in place of the photo.
pub struct Picture {
    pub texture: egui::TextureId,
    /// In pixels of the full-size photo, so the zoom stays the same.
    pub size: Vec2,
}

/// Converting a High Efficiency NEF to DNG, so that its sensor data can be edited.
#[derive(Debug, Clone, Default, PartialEq)]
pub enum Dng {
    /// Adobe's DNG Converter isn't installed.
    #[default]
    NoConverter,
    Converting,
    Failed(String),
}

pub struct PhotoEditor {
    photo: Option<(String, u8)>,
    item: Option<PhotoItem>,
    /// The file the edits are drawn on: the photo's own, or its original once it has been saved.
    original: Option<PhotoItem>,
    /// Quarter turns the original needs on top of the photo's own rotation.
    extra: u8,
    /// The photo has been saved, so its file doesn't look like the original.
    separate: bool,
    /// The original, drawn when there are no edits or they are hidden, if `separate`.
    whole: Option<TextureHandle>,
    /// How many pixels the copy being edited has for each of the original's.
    scale: f32,
    record: Record,
    /// The edits in the saved photo.
    kept: Edits,
    /// The photo's file is never written to, or it is a version. Its edits are kept as they are made.
    keeps_itself: bool,
    /// The edits last seen, and since when they haven't changed.
    quiet: Option<(Edits, f64)>,
    /// The edits that could not be written down. They are tried again when something changes, or when
    /// the photo is left.
    not_kept: Option<Edits>,
    /// Edits that were put back to before another program's change, and still have to be saved.
    needs_saving: bool,
    /// What was there before another program changed the photo.
    earlier: Option<Opening>,
    /// The photo from before Picasa edited it, which Picasa kept.
    picasa: Option<std::path::PathBuf>,
    /// That picture for Show Original, and how many pixels it has for each of the file's. It is
    /// read when it is first asked for.
    picasa_shown: Option<(TextureHandle, f32)>,
    picasa_reading: Option<mpsc::Receiver<Option<(ColorImage, f32)>>>,
    /// The photo that Picasa's original was already restored as.
    restored: Option<std::path::PathBuf>,
    /// Edits by a newer PicCraft, which must not be written over.
    unreadable: bool,
    /// The photo's file when it was opened.
    seen: Option<crate::file_meta::Stamp>,
    /// Another photo is on screen, while this one's edits are not saved.
    away: bool,
    /// Set by the window while a save is running, and what went wrong in the last one.
    pub saving: bool,
    /// What PicCraft is doing about a Nikon High Efficiency NEF.
    pub dng: Dng,
    /// **Try Again** was clicked.
    pub convert_asked: bool,
    pub message: Option<String>,
    /// Save was clicked.
    save_clicked: bool,
    branch_clicked: bool,
    restore_clicked: bool,
    /// Replaying the steps: the one to stop at, and when to show the next.
    replay: Option<(usize, f64)>,
    /// The photo's camera settings, ready for a frame.
    camera_line: Option<String>,
    edits: Edits,
    /// As they were at the last finished change. Undo goes back to these.
    settled: Edits,
    undo: Vec<Edits>,
    redo: Vec<Edits>,
    /// Which sections are open, in the order of `SECTIONS`.
    open: [bool; COUNT],
    /// The one just opened, to bring into view.
    opened: Option<Section>,
    tool: Tool,
    /// A color picker or list was open when this frame began. It closes before the keys are read.
    popup_open: bool,
    shape: usize,
    /// The shape turned on its side.
    turned: bool,
    crop: [f32; 4],
    crop_drag: Option<CropDrag>,
    /// Dragging moves the photo rather than the crop.
    crop_moves_photo: bool,
    /// How far the photo has been moved while cropping, as a part of its size on screen.
    crop_shift: Vec2,
    /// Red-eye and Retouch: the circle, as a part of the longest side.
    spot: [f32; 2],
    straightening: bool,
    /// The Straighten slider goes further, to have room for a drawn line's angle.
    wide_angle: bool,
    /// What the picture being edited was asked to start from, and what came: whether it is the
    /// camera's own, for a RAW started one way or the other.
    asked_start: Option<bool>,
    seen_start: Option<bool>,
    from_camera: Option<(bool, [u32; 2])>,
    /// Whether PicCraft can read this RAW's sensor data, asked when the camera's picture came.
    sensor: SensorData,
    demo_clipping: bool,
    /// Where the photo was last drawn.
    #[cfg(test)]
    pub drawn_at: Rect,
    /// The line being drawn, on screen.
    drawing: Option<[Pos2; 2]>,
    /// The line and the end of it being dragged.
    handle: Option<(usize, usize)>,
    /// The last line couldn't be used.
    bad_line: Option<&'static str>,
    /// The clicked place was too dark or bright to be a gray.
    bad_gray: bool,
    exporting: Option<u32>,
    /// Alt is held at a slider that can push tones past the end.
    clipping: Option<Clipping>,
    /// The original is on screen, because it was switched on or its button is held down.
    show_original: bool,
    original_on: bool,
    split: Split,
    /// Where the line is, from 0 to 1 of the part of the photo that can be seen.
    split_at: f32,
    split_drag: bool,
    /// The pointer is on the line, or dragging it.
    on_split: bool,
    /// The photo before the edits, straightened and cropped as in the edits beside it.
    before: Option<(TextureHandle, Edits)>,
    histogram: Option<Histogram>,
    /// The effect whose controls are open, as a place in `Effect::ALL`.
    open_effect: Option<usize>,
    /// Which effects are listed.
    group: Group,
    /// What Sharpen's sliders show while it is off. Its amount is 0.
    sharpen_off: Values,
    /// Size of the preview-size copy that is edited.
    base: Option<(usize, usize)>,
    /// A small copy of the photo before its edits, to read colors from.
    small: Option<Pixels>,
    shown: Option<Shown>,
    /// What was last asked for, whether the photo before the edits was too, and the cleaned RAW.
    asked: Option<(Edits, bool, bool)>,
    denoising: Option<Denoising>,
    /// This photo without its noise, once that was asked for.
    clean: Option<Arc<CleanRaw>>,
    denoise_failure: Option<String>,
    samples: Vec<TextureHandle>,
    failure: Option<String>,
    worker: Worker,
    disk: Arc<DiskCache>,
    /// The photo at its actual size, under Detail, while it is asked for.
    noise_on: bool,
    noise_view: Option<NoiseView>,
    noise_at: [f32; 2],
    /// What it shows, for which photo, and the whole photo's size.
    noise_seen: Option<((String, u8), Result<(TextureHandle, [usize; 2]), String>)>,
    saved: SavedEffects,
    save_form: SaveForm,
}

impl PhotoEditor {
    pub fn new(disk: Arc<DiskCache>, ctx: egui::Context, saved: Option<std::path::PathBuf>) -> Self {
        Self {
            photo: None,
            item: None,
            original: None,
            extra: 0,
            separate: false,
            whole: None,
            scale: 1.0,
            record: Record::default(),
            kept: Edits::default(),
            keeps_itself: false,
            quiet: None,
            not_kept: None,
            needs_saving: false,
            earlier: None,
            picasa: None,
            picasa_shown: None,
            picasa_reading: None,
            unreadable: false,
            seen: None,
            away: false,
            saving: false,
            message: None,
            save_clicked: false,
            branch_clicked: false,
            replay: None,
            camera_line: None,
            edits: Edits::default(),
            settled: Edits::default(),
            undo: Vec::new(),
            redo: Vec::new(),
            open: ctx.data(|d| d.get_temp(open_id())).unwrap_or(OPEN),
            opened: None,
            tool: Tool::None,
            popup_open: false,
            shape: 0,
            turned: false,
            crop: [0.0, 0.0, 1.0, 1.0],
            crop_drag: None,
            crop_moves_photo: false,
            crop_shift: Vec2::ZERO,
            spot: [0.012, 0.015],
            straightening: false,
            wide_angle: false,
            asked_start: None,
            seen_start: None,
            from_camera: None,
            sensor: SensorData::Readable,
            dng: Dng::default(),
            convert_asked: false,
            demo_clipping: false,
            #[cfg(test)]
            drawn_at: Rect::NOTHING,
            drawing: None,
            handle: None,
            clipping: None,
            bad_line: None,
            restored: None,
            restore_clicked: false,
            bad_gray: false,
            exporting: None,
            show_original: false,
            original_on: false,
            split: Split::Off,
            split_at: 0.5,
            split_drag: false,
            on_split: false,
            before: None,
            histogram: None,
            open_effect: None,
            group: Group::Light,
            sharpen_off: sharpen_off(),
            base: None,
            small: None,
            shown: None,
            asked: None,
            denoising: None,
            clean: None,
            denoise_failure: None,
            samples: Vec::new(),
            failure: None,
            worker: Worker::new(disk.clone(), ctx),
            disk,
            noise_on: false,
            noise_view: None,
            noise_at: [0.5, 0.5],
            noise_seen: None,
            saved: SavedEffects::load_from(saved),
            save_form: SaveForm { name: String::new(), tuning: false, frame: false, effects: NameList::default(), frame_name: String::new(), frames: NameList::default() },
        }
    }

    pub fn edits(&self) -> &Edits {
        &self.edits
    }

    pub fn photo_key(&self) -> Option<&str> {
        self.photo.as_ref().map(|(key, _)| key.as_str())
    }

    /// Everything asked for is on screen.
    pub fn is_ready(&self) -> bool {
        let wanted = self.wanted();
        self.base.is_some() && self.seen_start == wanted.camera_start && (!self.separate || self.whole.is_some()) && (wanted.is_none() || self.shown.as_ref().is_some_and(|s| s.edits == wanted)
            && (wanted.raw_denoise == 0.0 || !self.from_sensor() || self.shown.as_ref().is_some_and(|s| s.clean))
            && (self.split == Split::Off || self.before.as_ref().is_some_and(|b| b.1 == wanted.geometry())))
    }

    #[cfg(test)]
    pub fn change_for_test(&mut self, change: impl FnOnce(&mut Edits)) {
        change(&mut self.edits);
    }

    #[cfg(test)]
    pub fn crop_now(&self) -> [f32; 4] {
        self.crop
    }

    #[cfg(test)]
    pub fn clipping(&self) -> Option<Clipping> {
        self.clipping
    }

    #[cfg(test)]
    pub fn noise_seen(&self) -> Option<([usize; 2], [f32; 2])> {
        self.noise_seen.as_ref()?.1.as_ref().ok().map(|(_, whole)| (*whole, self.noise_at))
    }

    #[cfg(test)]
    pub fn denoised(&self) -> bool {
        self.clean.is_some()
    }

    #[cfg(test)]
    pub fn tool(&self) -> Tool {
        self.tool
    }

    #[cfg(test)]
    pub fn compare(&self) -> (Split, f32, bool) {
        (self.split, self.split_at, self.show_original)
    }

    /// Whether clicks and drags on the photo belong to the panel, rather than moving the photo.
    pub fn takes_pointer(&self) -> bool {
        !self.away && self.on_split || self.tool_ready()
    }

    fn tool_ready(&self) -> bool {
        !self.away && self.tool != Tool::None && self.base.is_some() && !self.show_original
    }

    /// Called every frame with the photo on screen. Another photo starts with the edits saved for it.
    /// If this one's are not saved it stays open, for the window to ask about.
    pub fn follow(&mut self, photo: &PhotoItem, rotation: u8, tags: &crate::tags::TagStore, ctx: &egui::Context) {
        if self.photo_key().is_some_and(|key| *key != photo.key) {
            self.stop_replay();
            self.away = self.saving || self.has_changes();
            if self.away { return; }
        }
        self.away = false;
        self.item = Some(photo.clone());
        if self.photo.as_ref().is_none_or(|(key, r)| *key != photo.key || *r != rotation) {
            let turned = self.photo.as_ref().filter(|(key, _)| *key == photo.key).map(|(_, r)| (rotation + 4 - r % 4) % 4);
            self.photo = Some((photo.key.clone(), rotation));
            if let Some(quarters) = turned {
                // The same photo, turned: everything done to it turns along.
                for e in [&mut self.edits, &mut self.settled, &mut self.kept].into_iter().chain(&mut self.undo).chain(&mut self.redo) { *e = e.turned(quarters); }
                if let Some(earlier) = self.earlier.take() {
                    self.earlier = Some(Opening { turn: (earlier.turn + quarters) % 4, history: earlier.history.turned(quarters), ..earlier });
                }
                self.crop = Edits { crop: Some(self.crop), ..Default::default() }.turned(quarters).crop.unwrap_or(self.crop);
                self.noise_at = (0..quarters).fold(self.noise_at, |[x, y], _| [1.0 - y, x]);
                if quarters % 2 == 1 && matches!(SHAPES[self.shape].1, Shape::Ratio(..)) { self.turned ^= true; }
            } else {
                self.open_saved(photo, rotation, tags, ctx);
                self.tool = Tool::None;
                self.open_effect = None;
                self.sharpen_off = sharpen_off();
                self.original_on = false;
                self.noise_at = [0.5, 0.5];
                (self.denoising, self.clean, self.denoise_failure) = (None, None, None);
            }
            self.reload();
        }
        self.work(ctx);
    }

    /// Starts on a photo, from its original and the edits saved for it if there are any.
    fn open_saved(&mut self, photo: &PhotoItem, rotation: u8, tags: &crate::tags::TagStore, ctx: &egui::Context) {
        let crate::model::PhotoSource::Disk(path) = &photo.source;
        let shown = self.disk.picasa_rotation_steps_for(path) + rotation;
        let version = photo.is_version();
        let find = if version { saved_edits::find_version } else { saved_edits::find };
        let mut found = find(path, tags.edits_for_photo(photo), shown);
        if version || found.open.record.file.is_none() {
            let usual = self.usual_start(photo, ctx);
            for state in &mut found.open.history.states { state.camera_start = state.camera_start.or(usual); }
        }
        self.seen = crate::file_meta::Stamp::of(path);
        (self.earlier, self.unreadable, self.needs_saving) = (found.earlier, found.unreadable, false);
        self.keeps_itself = version || saved_edits::keeps_only_steps(path);
        (self.quiet, self.not_kept) = (None, None);
        self.picasa = if version || self.unreadable || self.earlier.is_some() { None } else { saved_edits::picasa_original(path, &found.open.original) };
        (self.message, self.replay, self.save_clicked) = (None, None, false);
        self.restored = self.picasa.as_ref().and_then(|theirs| saved_edits::restored(path, theirs));
        self.kept = found.open.history.now().clone();
        self.start_from(found.open);
    }

    fn start_from(&mut self, open: Opening) {
        let History { mut states, at } = open.history;
        self.redo = states.split_off(at + 1);
        self.redo.reverse();
        self.edits = states.pop().unwrap_or_default();
        self.settled = self.edits.clone();
        self.undo = states;
        self.draw_on(open.original, open.turn, open.record);
    }

    /// Takes `original` as the file to draw the edits on. `turn` brings it to the way it is shown.
    fn draw_on(&mut self, original: std::path::PathBuf, turn: u8, record: Record) {
        let (Some(item), Some((_, rotation))) = (&self.item, &self.photo) else { return };
        let crate::model::PhotoSource::Disk(path) = &item.source;
        // What the library shows of a photo that keeps itself changes along with its edits.
        self.separate = self.keeps_itself || record.file.is_some() || original != *path;
        self.extra = (turn + 8 - self.disk.picasa_rotation_steps_for(&original) % 4 - rotation % 4) % 4;
        // The file itself is wanted here, so a version must not go by its own name.
        let key = if item.is_version() { original.to_string_lossy().into_owned() } else { item.key.clone() };
        let filename = item.file_name().to_string();
        self.original = Some(PhotoItem { source: crate::model::PhotoSource::Disk(original), key, filename, ..item.clone() });
        self.record = record;
    }

    /// Quarter turns to read the original with. Picasa's come on top.
    fn turn(&self) -> u8 {
        self.photo.as_ref().map_or(0, |(_, r)| (r + self.extra) % 4)
    }

    /// Goes back to the state another program's version took the place of.
    fn use_earlier(&mut self) {
        let Some(earlier) = self.earlier.take() else { return };
        self.start_from(earlier);
        self.draw_afresh();
        self.needs_saving = true;
        self.reload();
    }

    /// The original goes by the photo's name, so the editing thread would go on with the picture it
    /// has open. By its own name it is read.
    fn draw_afresh(&mut self) {
        if let Some(original) = &mut self.original {
            let crate::model::PhotoSource::Disk(path) = &original.source;
            original.key = path.to_string_lossy().into_owned();
        }
    }

    /// Picasa's original, and the quarter turns PicCraft has to give it to stand as it does here.
    pub fn to_restore(&self) -> Option<(std::path::PathBuf, u8)> {
        let theirs = self.picasa.clone()?;
        let turn = (self.disk.picasa_rotation_steps_for(&theirs) + self.photo.as_ref()?.1) % 4;
        Some((theirs, turn))
    }

    /// Picasa's original stays on screen. It isn't what the panel edits, so the tools are off.
    fn looking_at_picasas(&self) -> bool {
        self.original_on && self.picasa.is_some()
    }

    /// Reads Picasa's original for Show Original, the first time it is wanted.
    fn read_picasas(&mut self, ctx: &egui::Context) {
        if let Some(Ok(read)) = self.picasa_reading.as_ref().map(|rx| rx.try_recv()) {
            self.picasa_reading = None;
            match read {
                Some((image, scale)) => self.picasa_shown = Some((ctx.load_texture("picasa-original", image, egui::TextureOptions::LINEAR), scale)),
                // It can't be read, so it can't be offered.
                None => self.picasa = None,
            }
        }
        if !self.show_original || self.picasa_shown.is_some() || self.picasa_reading.is_some() { return; }
        let (Some(path), Some((_, rotation)), Some(item)) = (self.picasa.clone(), &self.photo, &self.item) else { return };
        let key = path.to_string_lossy().into_owned();
        let photo = PhotoItem { source: crate::model::PhotoSource::Disk(path), key, ..item.clone() };
        let job = Job { photo, rotation: *rotation, edits: Edits::default(), open: true, before: false, clean: None, separate: true };
        let (tx, rx) = mpsc::channel();
        self.picasa_reading = Some(rx);
        let (disk, ctx) = (self.disk.clone(), ctx.clone());
        std::thread::spawn(move || {
            let read = open_photo(&disk, &job).ok()
                .map(|o| (crate::color_profile::on_screen([o.pixels.w, o.pixels.h], o.pixels.to_rgb8(), o.to_srgb.as_deref()), o.scale));
            let _ = tx.send(read);
            ctx.request_repaint();
        });
    }

    pub fn has_changes(&self) -> bool {
        self.photo.is_some() && !same_picture(&self.edits, &self.kept)
    }

    /// Whether the edits are kept as they are made, so that there is nothing to save.
    pub fn keeps_itself(&self) -> bool {
        self.keeps_itself
    }

    /// Whether the edits of a photo that keeps itself should be written down now: they changed, and
    /// then nothing happened for a moment.
    pub fn should_keep(&mut self, ctx: &egui::Context) -> bool {
        if !self.keeps_itself || self.replay.is_some() || self.edits != self.settled || !self.has_changes() || !self.can_save()
            || self.not_kept.as_ref() == Some(&self.edits) { self.quiet = None; return false; }
        let now = ctx.input(|i| i.time);
        let since = match &self.quiet { Some((edits, since)) if *edits == self.edits => *since, _ => now };
        if now - since >= KEEP_AFTER { self.quiet = None; return true; }
        self.quiet = Some((self.edits.clone(), since));
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(KEEP_AFTER - (now - since) + 0.01));
        false
    }

    /// The edits were written down.
    pub fn kept_now(&mut self, saved: &Saved, edits: &Edits) {
        self.kept = edits.clone();
        self.record = saved.open.record.clone();
        (self.not_kept, self.message) = (None, None);
    }

    /// The edits could not be written down.
    pub fn keep_failed(&mut self, reason: String) {
        (self.not_kept, self.message) = (Some(self.edits.clone()), Some(reason));
    }

    pub fn can_save(&self) -> bool {
        !self.unreadable && self.base.is_some() && (self.has_changes() || self.needs_saving)
    }

    fn is_version(&self) -> bool {
        self.item.as_ref().is_some_and(PhotoItem::is_version)
    }

    /// Whether what is in the panel can become a new version.
    fn can_branch(&self) -> bool {
        !self.unreadable && self.earlier.is_none() && self.base.is_some() && !self.saving && self.replay.is_none()
    }

    /// Takes pasted edits as one more step. They still have to be saved. `false` if it can't now.
    pub fn take_edits(&mut self, edits: Edits) -> bool {
        if self.base.is_none() || self.saving || self.unreadable || self.looking_at_picasas() { return false; }
        self.stop_replay();
        self.settle();
        self.edits = edits;
        self.settle();
        self.tool = Tool::None;
        (self.bad_line, self.original_on) = (None, false);
        true
    }

    pub fn is_unreadable(&self) -> bool {
        self.unreadable
    }

    pub fn is_away(&self) -> bool {
        self.away
    }

    /// Forgets the photo and its edits. The next one on screen is opened.
    pub fn let_go(&mut self) {
        (self.photo, self.item, self.original, self.base, self.shown, self.whole) = (None, None, None, None, None, None);
        (self.denoising, self.clean, self.noise_view, self.noise_seen) = (None, None, None, None);
        (self.edits, self.settled, self.kept) = Default::default();
        (self.picasa, self.picasa_shown, self.picasa_reading, self.restored) = (None, None, None, None);
        self.undo.clear();
        self.redo.clear();
        (self.away, self.needs_saving, self.earlier, self.replay, self.message) = (false, false, None, None, None);
        (self.keeps_itself, self.quiet, self.not_kept) = (false, None, None);
        self.tool = Tool::None;
    }

    /// The photo open here has a new name or folder.
    pub fn renamed(&mut self, before: &str, after: &PhotoItem) {
        if self.photo_key() != Some(before) { return; }
        let turn = self.turn_from_file();
        if let Some((key, _)) = &mut self.photo { *key = after.key.clone(); }
        self.item = Some(after.clone());
        let crate::model::PhotoSource::Disk(path) = &after.source;
        // Picasa's original went along, and so did the note on how it is turned.
        self.disk.forget_picasa_notes();
        self.picasa = self.picasa.take().and_then(|_| saved_edits::picasa_original(path, path));
        self.restored = self.picasa.as_ref().and_then(|theirs| saved_edits::restored(path, theirs));
        let in_folder = self.original.as_ref().is_some_and(|o| { let crate::model::PhotoSource::Disk(p) = &o.source; p.parent() != Path::new(before).parent() });
        let record = std::mem::take(&mut self.record);
        self.draw_on(if in_folder { saved_edits::kept_path(path) } else { path.clone() }, turn, record);
        self.reload();
    }

    /// Quarter turns from the original's own file to the way it is shown, Picasa's included.
    fn turn_from_file(&self) -> u8 {
        let Some(crate::model::PhotoSource::Disk(path)) = self.original.as_ref().map(|o| &o.source) else { return 0 };
        (self.disk.picasa_rotation_steps_for(path) + self.turn()) % 4
    }

    /// What an exported copy is drawn from.
    pub fn original_for_copy(&self) -> Option<(std::path::PathBuf, u8)> {
        let crate::model::PhotoSource::Disk(path) = &self.original.as_ref()?.source;
        Some((path.clone(), self.turn_from_file()))
    }

    /// Everything a save needs. `replace` is for a photo another program has changed meanwhile.
    pub fn save_job(&mut self, camera_previews: crate::raw_settings::CameraPreviews, replace: bool) -> Option<SaveJob> {
        self.stop_replay();
        self.settle();
        let (original, turn) = self.original_for_copy()?;
        let crate::model::PhotoSource::Disk(photo) = &self.item.as_ref()?.source;
        let mut states = self.undo.clone();
        states.push(self.edits.clone());
        states.extend(self.redo.iter().rev().cloned());
        self.message = None;
        Some(SaveJob {
            photo: photo.clone(), seen: if replace { None } else { self.seen.clone() }, original, turn,
            history: History { states, at: self.undo.len() }, edits: self.edits_for_copy(), record: self.record.clone(),
            picasa: self.disk.picasa_rotation_steps_for(photo), rotation: self.photo.as_ref()?.1, camera_previews,
            version: self.is_version(),
        })
    }

    /// The photo open here was saved. `edits` and `rotation` are what the save started with.
    pub fn saved(&mut self, saved: &Saved, edits: &Edits, rotation: u8) {
        let Some((_, now)) = &mut self.photo else { return };
        // It may have been turned since.
        let since = (*now + 4 - rotation % 4) % 4;
        *now = (saved.rotation + since) % 4;
        self.kept = edits.turned(since);
        self.draw_on(saved.open.original.clone(), saved.open.turn + since, saved.open.record.clone());
        (self.needs_saving, self.earlier) = (false, None);
        if let Some(crate::model::PhotoSource::Disk(path)) = self.item.as_ref().map(|i| &i.source) { self.seen = crate::file_meta::Stamp::of(path); }
        self.whole = None;
        // The picture is the same, but now the original is needed beside it.
        self.ask_to_open();
    }

    fn ask_to_open(&mut self) {
        let Some(photo) = self.original.clone() else { return };
        self.asked = None;
        self.asked_start = self.edits.camera_start;
        let edits = Edits { camera_start: self.asked_start, ..Default::default() };
        self.worker.ask(Job { photo, rotation: self.turn(), edits, open: true, before: false, clean: None, separate: self.separate });
    }

    /// Opens the picture again, after a turn or for another photo.
    fn reload(&mut self) {
        self.crop_shift = Vec2::ZERO;
        self.handle = None;
        self.crop_drag = None;
        self.drawing = None;
        self.bad_line = None;
        self.bad_gray = false;
        self.save_form.effects.message.clear();
        self.save_form.frames.message.clear();
        self.before = None;
        (self.picasa_shown, self.picasa_reading) = (None, None);
        self.histogram = None;
        self.base = None;
        self.small = None;
        self.shown = None;
        self.whole = None;
        self.samples.clear();
        self.failure = None;
        self.ask_to_open();
    }

    /// Takes what the worker finished, and asks for what is wanted now.
    fn work(&mut self, ctx: &egui::Context) {
        let Some(photo) = self.original.clone() else { return };
        self.read_picasas(ctx);
        let rotation = self.turn();
        for done in self.worker.finished() {
            if photo.key != done.photo.0 || done.photo.1 != rotation {
                continue;
            }
            match done.result {
                Err(reason) => self.failure = Some(reason),
                Ok(Work::Opened { size, small, samples, histogram, start, from_camera, sensor, scale, whole }) => {
                    self.scale = scale;
                    if let Some(whole) = whole { self.whole = Some(ctx.load_texture("photo-original", whole, egui::TextureOptions::LINEAR)); }
                    (self.seen_start, self.from_camera, self.sensor) = (start, from_camera, sensor);
                    self.small = Some(small);
                    self.base = Some(size);
                    self.histogram = Some(histogram);
                    self.samples = samples.into_iter().enumerate()
                        .map(|(i, image)| ctx.load_texture(format!("edit-sample-{i}"), image, egui::TextureOptions::LINEAR))
                        .collect();
                }
                Ok(Work::Edited { image, edits, inner, histogram, before, clean }) => {
                    if let Some(image) = before {
                        let texture = ctx.load_texture("photo-before-edits", image, egui::TextureOptions::LINEAR);
                        self.before = Some((texture, edits.geometry()));
                    }
                    let image = Arc::new(image);
                    let texture = ctx.load_texture("edited-photo", image.clone(), egui::TextureOptions::LINEAR);
                    self.shown = Some(Shown { clean, texture, image, edits, inner, histogram });
                }
            }
        }
        // A change is made to be seen.
        if self.edits != self.settled { self.original_on = false; }
        // One undo step for each change, however long the slider was dragged or the words are.
        if !ctx.input(|i| i.pointer.any_down()) && !ctx.wants_keyboard_input() { self.settle(); }
        self.go_on_replaying(ctx);
        self.denoise(&photo, ctx);
        let wanted = self.wanted();
        let before = self.split != Split::Off;
        let clean = self.clean.clone().filter(|_| wanted.raw_denoise > 0.0 && self.from_sensor());
        if self.base.is_some() && self.asked_start != wanted.camera_start {
            self.asked_start = wanted.camera_start;
            (self.asked, self.before) = (None, None);
            self.worker.ask(Job { photo: photo.clone(), rotation, edits: wanted.clone(), open: true, before, clean: clean.clone(), separate: self.separate });
        }
        if self.base.is_some() && !wanted.is_none() && self.asked.as_ref().is_none_or(|(e, b, c)| *e != wanted || *b != before || *c != clean.is_some()) {
            self.asked = Some((wanted.clone(), before, clean.is_some()));
            self.worker.ask(Job { photo: photo.clone(), rotation, edits: wanted, open: false, before, clean, separate: self.separate });
        }
    }

    /// Whether the picture being edited was made from a RAW's sensor data.
    fn from_sensor(&self) -> bool {
        let Some(crate::model::PhotoSource::Disk(path)) = self.item.as_ref().map(|p| &p.source) else { return false };
        crate::scanner::is_raw_extension(path) && match (self.edits.camera_start, self.from_camera) {
            (_, Some((camera, _))) => !camera,
            (Some(camera), None) => !camera,
            (None, None) => !self.disk.shows_camera_picture(path),
        }
    }

    /// Starts, stops or finishes Denoise RAW, as the edits ask.
    fn denoise(&mut self, photo: &PhotoItem, ctx: &egui::Context) {
        if self.edits.raw_denoise == 0.0 || !self.from_sensor() {
            self.denoising = None;
            return;
        }
        if self.clean.is_some() { return; }
        let crate::model::PhotoSource::Disk(path) = &photo.source;
        match self.denoising.get_or_insert_with(|| Denoising::start(path.clone(), ctx.clone())).result.try_recv() {
            Err(mpsc::TryRecvError::Empty) => { ctx.request_repaint_after(std::time::Duration::from_millis(150)); return; }
            Ok(Ok(clean)) => self.clean = Some(clean),
            failed => {
                self.denoise_failure = Some(if let Ok(Err(reason)) = failed { reason } else { "The RAW could not be denoised".into() });
                // Not an edit, as nothing came of it.
                self.edits.raw_denoise = 0.0;
                self.settled.raw_denoise = 0.0;
            }
        }
        self.denoising = None;
    }

    /// What a RAW starts from: what was last chosen, until PicCraft closes. `None` for what RAW
    /// Settings already gives.
    fn usual_start(&self, photo: &PhotoItem, ctx: &egui::Context) -> Option<bool> {
        let crate::model::PhotoSource::Disk(path) = &photo.source;
        if !crate::scanner::is_raw_extension(path) { return None; }
        ctx.data(|d| d.get_temp::<bool>(start_id())).filter(|camera| *camera != self.disk.shows_camera_picture(path))
    }

    /// Whether the open photo is a High Efficiency NEF. Whatever RAW Settings says, there is only the
    /// camera's picture to edit in one.
    pub fn is_high_efficiency(&self) -> bool {
        let known = !self.away && self.item.is_some() && self.base.is_some() && self.seen_start == self.edits.camera_start;
        known && self.sensor == SensorData::HighEfficiency && self.from_camera.is_some_and(|(camera, _)| camera)
    }

    /// For a RAW, whether it is really the sensor data that is being edited, and the choice between that
    /// and the camera's own picture.
    fn start_choice(&mut self, ui: &mut Ui) {
        let Some(crate::model::PhotoSource::Disk(path)) = self.item.as_ref().map(|p| &p.source) else { return };
        let Some(format) = crate::scanner::raw_format(path) else { return };
        let usual = self.disk.shows_camera_picture(path);
        let now = self.edits.camera_start.unwrap_or(usual);
        let waiting = self.seen_start != self.edits.camera_start || self.from_camera.is_none();
        let choose = |editor: &mut Self, ui: &Ui, camera: bool| {
            editor.edits.camera_start = Some(camera);
            ui.data_mut(|d| d.insert_temp(start_id(), camera));
        };
        let camera_came = self.from_camera.is_some_and(|(camera, _)| camera);
        let (fill, line) = if waiting || !camera_came { (Color32::from_rgb(0xE6, 0xF3, 0xE6), Color32::from_rgb(0x9C, 0xC4, 0x9C)) }
            else { (Color32::from_rgb(0xFF, 0xF1, 0xC9), Color32::from_rgb(0xE3, 0xC4, 0x6A)) };
        let mut switch = false;
        egui::Frame::none().fill(fill).rounding(Rounding::same(4.0)).stroke(Stroke::new(1.0_f32, line))
            .inner_margin(egui::Margin::symmetric(8.0, 5.0)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 2.0;
            let small = |ui: &mut Ui, text: &str| { ui.add(egui::Label::new(RichText::new(text).size(11.5)).wrap()); };
            if waiting {
                ui.horizontal(|ui| { ui.spinner(); ui.label("Reading the RAW..."); });
            } else if !camera_came {
                ui.label(RichText::new(FROM_SENSOR).strong().size(12.5));
                if now { small(ui, "This RAW holds no camera picture large enough to edit."); }
            } else {
                ui.label(RichText::new(FROM_CAMERA).strong().size(12.5));
                if self.sensor == SensorData::HighEfficiency {
                    match &self.dng {
                        Dng::NoConverter => {
                            small(ui, "This is a Nikon High Efficiency file, and PicCraft can't read its sensor data. The camera's picture has less to work with in dark and bright areas.");
                            if ui.button(EDIT_RAW_DATA).on_hover_text("PicCraft can convert these files to DNG with Adobe's free DNG Converter").clicked() { crate::ui::nef_help::ask(ui.ctx()); }
                        }
                        Dng::Converting => {
                            ui.horizontal(|ui| { ui.spinner(); ui.label(CONVERTING); });
                            small(ui, "In a few seconds you go on with the RAW data. Your edits stay.");
                        }
                        Dng::Failed(reason) => {
                            small(ui, &format!("It could not be converted to DNG. {reason}."));
                            self.convert_asked |= ui.button("Try Again").clicked();
                        }
                    }
                } else if self.sensor == SensorData::Unreadable {
                    small(ui, "PicCraft can't read this RAW's sensor data. The camera's picture has less to work with in dark and bright areas.");
                } else {
                    small(ui, &if self.edits.camera_start == Some(true) { "Camera Look is chosen for this photo.".to_string() }
                        else { format!("RAW Settings has Camera chosen for {format} files.") });
                    switch = ui.button("Use the RAW Data").on_hover_text("Start this photo from the sensor data. Your edits stay.").clicked();
                }
            }
        });
        if switch { choose(self, ui, false); }
        // Both would give the same picture.
        if !waiting && self.sensor != SensorData::Readable { return; }
        ui.horizontal(|ui| {
            ui.label("Start from").on_hover_text("For this photo only. RAW Settings and the rest of the library stay as they are. Other RAWs you edit start the same way until PicCraft closes.");
            for (camera, label, hint) in [
                (true, "Camera Look", "The picture the camera made and stored in the RAW, with its contrast, colors and sharpening"),
                (false, "Plain RAW", "Made from the sensor data, with the camera's white balance and colors but no contrast or style added"),
            ] {
                if ui.selectable_label(now == camera, label).on_hover_text(hint).clicked() && now != camera { choose(self, ui, camera); }
            }
        });
        if let Some((true, [w, h])) = self.from_camera.filter(|_| !waiting) {
            note(ui, &format!("The camera's picture is {w} x {h}. An edited copy can't be larger."));
        }
    }

    /// The edits to draw. While cropping, the whole picture is shown with the crop drawn on it.
    fn wanted(&self) -> Edits {
        let mut edits = self.edits.clone();
        if self.tool == Tool::Crop {
            edits.crop = None;
            edits.frame = None;
        }
        edits.clipping = self.clipping;
        // The words are drawn on top, so typing doesn't redo the picture.
        if let Some(frame) = &mut edits.frame {
            // A Showcase frame makes room for the letters, and more for a second line. Any text
            // stands for that line, so only its first letter redoes the picture.
            let showcase = frame.style == FrameStyle::Showcase;
            let size = if showcase { frame.caption.size } else { 0.0 };
            let second = showcase && !self.words(frame).lines[1].trim().is_empty();
            let lines = [String::new(), if second { "2".into() } else { String::new() }];
            frame.caption = Caption { size, lines, ..Default::default() };
            frame.camera_line = false;
        }
        edits
    }

    /// Makes what changed since the last time one undo step.
    fn settle(&mut self) {
        if self.edits != self.settled {
            self.undo.push(std::mem::replace(&mut self.settled, self.edits.clone()));
            // The first is the photo before any.
            if self.undo.len() > saved_edits::MOST_STEPS { self.undo.remove(1); }
            self.redo.clear();
            self.replay = None;
        }
    }

    /// The edited picture, if it differs from the photo. `full` is the photo's full size.
    pub fn picture(&self, full: Option<Vec2>) -> Option<Picture> {
        if self.away { return None; }
        let (w, h) = self.base?;
        let full = if self.separate { Some(Vec2::new(w as f32, h as f32) / self.scale) } else { full };
        if let Some((texture, scale)) = self.picasa_shown.as_ref().filter(|_| self.show_original) {
            return Some(Picture { texture: texture.id(), size: texture.size_vec2() / *scale });
        }
        if self.show_original || self.wanted().is_none() {
            // Until it is saved, the photo's own file is the original.
            let whole = self.whole.as_ref()?;
            return Some(Picture { texture: whole.id(), size: whole.size_vec2() / self.scale });
        }
        let shown = self.shown.as_ref()?;
        let grow = full.map_or(1.0, |f| f.max_elem() / w.max(h) as f32);
        Some(Picture { texture: shown.texture.id(), size: shown.texture.size_vec2() * grow })
    }

    /// The last finished picture, to show as the photo's thumbnail. `None` while it isn't the photo as
    /// it will look.
    pub fn thumbnail(&self) -> Option<TextureHandle> {
        if self.away || self.base.is_none() || self.tool == Tool::Crop || self.clipping.is_some() { return None; }
        if self.wanted().is_none() { return self.whole.clone(); }
        self.shown.as_ref().filter(|s| s.edits.clipping.is_none()).map(|s| s.texture.clone())
    }

    fn step(&mut self, back: bool) {
        self.settle();
        let (from, to) = if back { (&mut self.undo, &mut self.redo) } else { (&mut self.redo, &mut self.undo) };
        if let Some(edits) = from.pop() {
            to.push(std::mem::replace(&mut self.edits, edits.clone()));
            self.settled = edits;
            self.original_on = false;
        }
    }

    /// Goes to a step, counted from the photo before any.
    fn go_to(&mut self, step: usize) {
        self.settle();
        while self.undo.len() > step { self.step(true); }
        while self.undo.len() < step && !self.redo.is_empty() { self.step(false); }
        self.tool = Tool::None;
    }

    fn stop_replay(&mut self) {
        if let Some((last, _)) = self.replay.take() { self.go_to(last); }
    }

    fn go_on_replaying(&mut self, ctx: &egui::Context) {
        const PAUSE: f64 = 0.8;
        let Some((last, next)) = self.replay else { return };
        let now = ctx.input(|i| i.time);
        ctx.request_repaint_after(std::time::Duration::from_millis(50));
        if !self.is_ready() || now < next { return; }
        if self.undo.len() >= last { self.replay = None; return; }
        self.step(false);
        self.replay = Some((last, now + PAUSE));
    }

    /// Every step so far. A click goes to it.
    fn history_section(&mut self, ui: &mut Ui) {
        let states: Vec<&Edits> = self.undo.iter().chain([&self.settled]).chain(self.redo.iter().rev()).collect();
        let at = self.undo.len();
        let saved = self.record.file.as_ref().and_then(|_| states.iter().rposition(|s| same_picture(s, &self.kept)));
        let names: Vec<String> = std::iter::once("Original".to_string()).chain(states.windows(2).map(|w| step_name(w[0], w[1]))).collect();
        let mut chosen = None;
        egui::ScrollArea::vertical().id_salt("edit_steps").min_scrolled_height(190.0).max_height(190.0).auto_shrink([false, true]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            for (i, name) in names.iter().enumerate() {
                let mut words = RichText::new(if saved == Some(i) { format!("{name}  (saved)") } else { name.clone() });
                // Undone, and gone once something else is changed.
                if i > at { words = words.color(palette::TEXT_MUTED).italics(); }
                let row = ui.push_id(i, |ui| ui.selectable_label(i == at, words)).inner;
                if i == at && names.len() > 7 && ui.data(|d| d.get_temp::<usize>(egui::Id::new("edit_step_seen"))) != Some(at) {
                    row.scroll_to_me(None);
                    ui.data_mut(|d| d.insert_temp(egui::Id::new("edit_step_seen"), at));
                }
                if row.on_hover_text("Go to this step").clicked() { chosen = Some(i); }
            }
        });
        if let Some(step) = chosen {
            self.replay = None;
            self.go_to(step);
        }
        ui.horizontal(|ui| {
            if self.replay.is_some() {
                if ui.button("Stop").clicked() { self.stop_replay(); }
            } else if ui.add_enabled(at > 0, egui::Button::new("Replay")).on_hover_text("Watch the edits being made, one after another").clicked() {
                self.go_to(0);
                self.replay = Some((at, ui.input(|i| i.time) + 0.8));
            }
            let name = if self.is_version() { "version" } else { "photo" };
            let can = self.record.file.is_some() && !does_nothing(&self.kept) && !self.saving && !self.unreadable;
            if ui.add_enabled(can, egui::Button::new("Revert to Original"))
                .on_hover_text(if self.keeps_itself { "Shows the photo as it was before any edits. The steps stay here, so Undo brings them back." }
                    else { "Puts the photo back as it was before any edits, and saves it. The steps stay here, so Undo and Save bring them back." })
                .on_disabled_hover_text(format!("This {name} has no saved edits.")).clicked()
            {
                self.replay = None;
                if !does_nothing(&self.edits) { self.edits = Edits { camera_start: self.edits.camera_start, ..Default::default() }; }
                self.tool = Tool::None;
                self.save_clicked = !self.keeps_itself;
            }
        });
        let when = if self.keeps_itself { "" } else { " when you save" };
        note(ui, &format!("The newest {} steps are kept with the photo{when}.", saved_edits::MOST_STEPS));
    }

    /// Returns whether a key was used. Esc leaves the tool in use first.
    pub fn handle_keys(&mut self, ctx: &egui::Context) -> bool {
        let command = |key: Key, shift: bool| ctx.input(|i| i.modifiers.command && i.modifiers.shift == shift && i.key_pressed(key));
        if self.popup_open && ctx.input(|i| i.key_pressed(Key::Escape)) {
            // An open color picker or list closes, and nothing else.
            ctx.memory_mut(|m| m.close_popup());
        } else if command(Key::Z, false) {
            self.step(true);
        } else if command(Key::Y, false) || command(Key::Z, true) {
            self.step(false);
        } else if self.tool != Tool::None && ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.tool = Tool::None;
        } else if self.tool == Tool::Crop && ctx.input(|i| i.key_pressed(Key::Enter)) {
            self.apply_crop();
        } else if self.is_open(Section::Effects) && self.open_effect.is_some() && ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.open_effect = None;
        } else if ctx.input(|i| i.modifiers.is_none() && i.key_pressed(Key::Backslash)) {
            self.original_on ^= true;
        } else {
            return false;
        }
        true
    }

    fn apply_crop(&mut self) {
        let [x0, y0, x1, y1] = self.crop;
        let whole = x0 < 0.002 && y0 < 0.002 && x1 > 0.998 && y1 > 0.998;
        self.edits.crop = (!whole).then_some(self.crop);
        self.tool = Tool::None;
    }

    /// Width over height of the crop, in the photo's own pixels.
    fn ratio(&self) -> Option<f32> {
        let (w, h) = self.base?;
        let ratio = match SHAPES[self.shape].1 {
            Shape::Free => return None,
            Shape::Original => w as f32 / h as f32,
            Shape::Ratio(a, b) => a / b,
        };
        Some(if self.turned { 1.0 / ratio } else { ratio })
    }

    /// The same, for a crop measured from 0 to 1 each way.
    fn unit_ratio(&self) -> Option<f32> {
        let (w, h) = self.base?;
        Some(self.ratio()? * h as f32 / w as f32)
    }

    /// Makes the largest crop of the chosen shape, in the middle.
    fn fit_crop_to_shape(&mut self) {
        let Some(r) = self.unit_ratio() else { return };
        let (w, h) = if r >= 1.0 { (1.0, 1.0 / r) } else { (r, 1.0) };
        self.crop = [(1.0 - w) / 2.0, (1.0 - h) / 2.0, (1.0 + w) / 2.0, (1.0 + h) / 2.0];
    }

    fn drag_crop(&mut self, start: bool, on: Pos2, area: Rect) {
        let at = |p: Pos2| [
            ((p.x - area.left()) / area.width()).clamp(0.0, 1.0),
            ((p.y - area.top()) / area.height()).clamp(0.0, 1.0),
        ];
        let [x0, y0, x1, y1] = self.crop;
        if start {
            let near = |a: f32, b: f32, size: f32| ((a - b) * size).abs() <= GRAB;
            // Unclamped, so grabbing just outside the photo still finds its edge.
            let x = (on.x - area.left()) / area.width();
            let y = (on.y - area.top()) / area.height();
            let sides = [near(x, x0, area.width()), near(y, y0, area.height()), near(x, x1, area.width()), near(y, y1, area.height())];
            let within = |v: f32, a: f32, b: f32, size: f32| v > a - GRAB / size && v < b + GRAB / size;
            let close = within(x, x0, x1, area.width()) && within(y, y0, y1, area.height());
            let corner = close && (sides[0] || sides[2]) && (sides[1] || sides[3]);
            self.crop_drag = Some(if corner {
                CropDrag::From([if sides[2] { x0 } else { x1 }, if sides[3] { y0 } else { y1 }])
            } else if let Some(side) = sides.iter().position(|&s| s && close).filter(|_| self.unit_ratio().is_none()) {
                CropDrag::Edge(side)
            } else if x > x0 && x < x1 && y > y0 && y < y1 && (x1 - x0 < 0.998 || y1 - y0 < 0.998) {
                CropDrag::Move { start: self.crop, at: at(on) }
            } else {
                CropDrag::From(at(on))
            });
        }
        // The whole photo has nowhere to go.
        if start && self.crop_moves_photo && (x1 - x0 < 0.998 || y1 - y0 < 0.998) && !matches!(self.crop_drag, Some(CropDrag::Edge(_))) && !self.on_corner(on, area) {
            self.crop_drag = Some(CropDrag::Photo { start: self.crop, shift: self.crop_shift, at: on, size: area.size() });
        }
        let [x, y] = at(on);
        const LEAST: f32 = 0.02;
        match self.crop_drag {
            None => {}
            Some(CropDrag::From([ax, ay])) => {
                let (mut w, mut h) = ((x - ax).abs().max(LEAST), (y - ay).abs().max(LEAST));
                // Room on the side the pointer is, or the other when there is none.
                let right = if x == ax { ax < 0.5 } else { x > ax };
                let down = if y == ay { ay < 0.5 } else { y > ay };
                let room = (if right { 1.0 - ax } else { ax }, if down { 1.0 - ay } else { ay });
                if let Some(r) = self.unit_ratio() {
                    // Follows whichever direction was dragged further.
                    w = w.max(h * r).min(room.0).min(room.1 * r);
                    h = w / r;
                }
                let (w, h) = (w.min(room.0), h.min(room.1));
                let left = if right { ax } else { ax - w };
                let top = if down { ay } else { ay - h };
                if w > 0.001 && h > 0.001 { self.crop = [left, top, left + w, top + h]; }
            }
            Some(CropDrag::Edge(side)) => match side {
                0 => self.crop[0] = x.min(x1 - LEAST).max(0.0),
                1 => self.crop[1] = y.min(y1 - LEAST).max(0.0),
                2 => self.crop[2] = x.max(x0 + LEAST).min(1.0),
                _ => self.crop[3] = y.max(y0 + LEAST).min(1.0),
            },
            Some(CropDrag::Move { start: [l, t, r, b], at }) => {
                let dx = (x - at[0]).clamp(-l, 1.0 - r);
                let dy = (y - at[1]).clamp(-t, 1.0 - b);
                self.crop = [l + dx, t + dy, r + dx, b + dy];
            }
            Some(CropDrag::Photo { start: [l, t, r, b], shift, at, size }) => {
                let dx = ((at.x - on.x) / size.x).clamp(-l, 1.0 - r);
                let dy = ((at.y - on.y) / size.y).clamp(-t, 1.0 - b);
                self.crop = [l + dx, t + dy, r + dx, b + dy];
                self.crop_shift = shift - Vec2::new(dx, dy);
            }
        }
    }

    fn on_corner(&self, p: Pos2, area: Rect) -> bool {
        let [x0, y0, x1, y1] = self.crop;
        [(x0, y0), (x1, y0), (x0, y1), (x1, y1)].iter().any(|(x, y)| {
            let away = area.lerp_inside(Vec2::new(*x, *y)) - p;
            away.x.abs() <= GRAB && away.y.abs() <= GRAB
        })
    }

    /// How far to move the photo on screen while it is dragged under the crop, as a part of its size.
    pub fn crop_shift(&self) -> Vec2 {
        if self.tool == Tool::Crop && !self.show_original { self.crop_shift } else { Vec2::ZERO }
    }

    /// Draws the tool in use over the photo, and acts on clicks and drags. `drawn` is where the
    /// picture is, frame included.
    pub fn on_canvas(&mut self, ui: &Ui, painter: &egui::Painter, drawn: Rect, canvas: &egui::Response) {
        #[cfg(test)]
        { self.drawn_at = drawn; }
        if self.straightening && !self.show_original {
            for i in 1..12 {
                let t = i as f32 / 12.0;
                let line = Stroke::new(1.0_f32, Color32::from_white_alpha(if i % 3 == 0 { 120 } else { 55 }));
                painter.vline(egui::lerp(drawn.x_range(), t), drawn.y_range(), line);
                painter.hline(drawn.x_range(), egui::lerp(drawn.y_range(), t), line);
            }
        }
        self.draw_caption(ui, painter, drawn);
        self.draw_split(ui, painter, drawn, canvas);
        if !self.tool_ready() || self.on_split {
            return;
        }
        let shown = self.shown.as_ref().filter(|_| !self.wanted().is_none());
        if self.tool == Tool::Crop {
            // Until the whole picture is back, the crop would be drawn in the wrong place.
            if shown.is_some_and(|s| s.edits != self.wanted()) || (shown.is_none() && !self.wanted().is_none()) {
                return;
            }
            if let Some(p) = canvas.interact_pointer_pos() {
                if canvas.drag_started_by(egui::PointerButton::Primary) {
                    let from = ui.input(|i| i.pointer.press_origin()).unwrap_or(p);
                    self.drag_crop(true, from, drawn);
                }
                if canvas.dragged_by(egui::PointerButton::Primary) { self.drag_crop(false, p, drawn); }
            }
            if canvas.drag_stopped() { self.crop_drag = None; }
            self.draw_crop(painter, drawn);
            if canvas.hovered() {
                let part = self.crop[2] - self.crop[0] < 0.998 || self.crop[3] - self.crop[1] < 0.998;
                ui.ctx().set_cursor_icon(if self.crop_moves_photo && part { egui::CursorIcon::Grab } else { egui::CursorIcon::Crosshair });
            }
            return;
        }
        let whole = [0.0, 0.0, 1.0, 1.0];
        let inner = shown.map_or(whole, |s| s.inner);
        let edits = shown.map_or_else(Edits::default, |s| s.edits.clone());
        let photo = Rect::from_min_max(
            drawn.lerp_inside(Vec2::new(inner[0], inner[1])),
            drawn.lerp_inside(Vec2::new(inner[2], inner[3])),
        );
        let Some((w, h)) = self.base else { return };
        if self.tool == Tool::Lines {
            self.draw_lines(ui, painter, photo, &edits, canvas);
            return;
        }
        if let Tool::FrameColor(part) = self.tool {
            let Some(p) = canvas.hover_pos().filter(|p| photo.contains(*p)) else { return };
            let (Some(shown), Some(frame)) = (shown, &mut self.edits.frame) else { return };
            let color = color_at(&shown.image, [(p.x - drawn.left()) / drawn.width(), (p.y - drawn.top()) / drawn.height()]);
            ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
            let swatch = Rect::from_min_size(p + Vec2::new(14.0, -42.0), Vec2::splat(28.0));
            painter.rect(swatch.expand(1.0), Rounding::same(4.0), Color32::WHITE, Stroke::new(1.0_f32, Color32::from_black_alpha(150)));
            painter.rect_filled(swatch.shrink(1.0), Rounding::same(3.0), Color32::from_rgb(color[0], color[1], color[2]));
            if canvas.clicked() {
                *match part {
                    FramePart::Main => &mut frame.color,
                    FramePart::Outer => &mut frame.outer_color,
                    FramePart::Text => &mut frame.caption.color,
                } = color;
                self.tool = Tool::None;
            }
            return;
        }
        if self.tool == Tool::NoiseSpot {
            if let Some(p) = canvas.interact_pointer_pos().filter(|p| canvas.clicked() && photo.contains(*p)) {
                self.noise_at = edits.to_original([(p.x - photo.left()) / photo.width(), (p.y - photo.top()) / photo.height()], (w, h)).map(|v| v.clamp(0.0, 1.0));
                self.tool = Tool::None;
            }
            if canvas.hovered() { ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair); }
            return;
        }
        if self.tool == Tool::Neutral {
            if let (Some(p), Some(small)) = (canvas.interact_pointer_pos().filter(|p| canvas.clicked() && photo.contains(*p)), &self.small) {
                let at = edits.to_original([(p.x - photo.left()) / photo.width(), (p.y - photo.top()) / photo.height()], (w, h));
                match neutral(small, &self.edits, at) {
                    Some((temperature, tint)) => {
                        (self.edits.tune.temperature, self.edits.tune.tint) = (temperature, tint);
                        (self.tool, self.bad_gray) = (Tool::None, false);
                    }
                    None => self.bad_gray = true,
                }
            }
            if canvas.hovered() { ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair); }
            return;
        }
        if self.tool == Tool::Focus {
            let pressed = canvas.clicked() || canvas.dragged_by(egui::PointerButton::Primary);
            if let Some(p) = canvas.interact_pointer_pos().filter(|_| pressed) {
                let at = [((p.x - photo.left()) / photo.width()).clamp(0.0, 1.0), ((p.y - photo.top()) / photo.height()).clamp(0.0, 1.0)];
                self.edits.focus = Some(edits.to_original(at, (w, h)));
            }
            let at = self.edits.focus.map_or([0.5, 0.5], |f| edits.from_original(f, (w, h)));
            let spot = photo.lerp_inside(Vec2::new(at[0], at[1]));
            for (width, color) in [(3.5_f32, Color32::from_black_alpha(130)), (1.5, Color32::WHITE)] {
                painter.circle_stroke(spot, 14.0, Stroke::new(width, color));
                for way in [Vec2::X, Vec2::Y, -Vec2::X, -Vec2::Y] {
                    painter.line_segment([spot + way * 9.0, spot + way * 19.0], Stroke::new(width, color));
                }
            }
            if canvas.hovered() { ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair); }
            return;
        }
        let kind = if self.tool == Tool::RedEye { FixKind::RedEye } else { FixKind::Retouch };
        let radius = self.spot[usize::from(kind == FixKind::Retouch)];
        // The circle covers the same part of the photo at any zoom or crop.
        let part = edits.crop.map_or(1.0, |c| c[2] - c[0]);
        let on_screen = radius * w.max(h) as f32 / (w as f32 * part) * photo.width();
        let Some(p) = canvas.hover_pos().filter(|p| photo.contains(*p)) else { return };
        ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        painter.circle_stroke(p, on_screen, Stroke::new(3.0_f32, Color32::from_black_alpha(130)));
        painter.circle_stroke(p, on_screen, Stroke::new(1.5_f32, Color32::WHITE));
        if canvas.clicked() {
            let at = [(p.x - photo.left()) / photo.width(), (p.y - photo.top()) / photo.height()];
            self.edits.fixes.push(Fix { kind, at: edits.to_original(at, (w, h)), radius });
        }
    }

    /// The lines for straightening: those in use, and the one being drawn. `photo` is where the photo
    /// is on screen, and `edits` what is done to it there.
    fn draw_lines(&mut self, ui: &Ui, painter: &egui::Painter, photo: Rect, edits: &Edits, canvas: &egui::Response) {
        let Some(size) = self.base else { return };
        let stroke = |ends: [Pos2; 2], color: Color32| {
            painter.line_segment(ends, Stroke::new(4.0_f32, Color32::from_black_alpha(140)));
            painter.line_segment(ends, Stroke::new(2.0_f32, color));
            for end in ends { painter.circle(end, 4.5, color, Stroke::new(1.0_f32, Color32::from_black_alpha(170))); }
        };
        let place = |line: &Line| line.map(|p| edits.from_original(p, size)).map(|p| photo.lerp_inside(Vec2::new(p[0], p[1])));
        let to_photo = |p: Pos2| edits.to_original([(p.x - photo.left()) / photo.width(), (p.y - photo.top()) / photo.height()], size);
        let near = |p: Pos2| edits.lines.iter().enumerate().find_map(|(i, line)| {
            place(line).iter().position(|end| end.distance(p) <= GRAB).map(|end| (i, end))
        });
        let press = ui.input(|i| i.pointer.press_origin());
        if canvas.drag_started_by(egui::PointerButton::Primary) { self.handle = press.and_then(near); }
        for (i, line) in edits.lines.iter().enumerate() {
            if self.handle.is_none_or(|(held, _)| held != i) { stroke(place(line), Color32::from_rgb(0x4F, 0xD0, 0xFF)); }
        }
        if let Some(p) = canvas.hover_pos() {
            ui.ctx().set_cursor_icon(if self.handle.is_some() { egui::CursorIcon::Grabbing } else if near(p).is_some() { egui::CursorIcon::Grab } else { egui::CursorIcon::Crosshair });
        }
        if let Some(p) = canvas.interact_pointer_pos().filter(|_| canvas.dragged_by(egui::PointerButton::Primary)) {
            // The end that stays: the other end of a held line, or where a new one began.
            let from = match self.handle.and_then(|(i, end)| Some(place(edits.lines.get(i)?)[1 - end])) {
                Some(stays) => stays,
                None => photo.clamp(self.drawing.map_or_else(|| press.unwrap_or(p), |d| d[0])),
            };
            let ends = [from, photo.clamp(p)];
            self.drawing = Some(ends);
            stroke(ends, Color32::from_rgb(0xFF, 0xC8, 0x3D));
        }
        if canvas.drag_stopped() {
            let held = self.handle.take();
            // A slip of the mouse is not a line.
            if let Some(ends) = self.drawing.take().filter(|[a, b]| a.distance(*b) > 24.0) {
                match held {
                    // The photo is put right again once the end is let go.
                    Some((i, end)) if i < self.edits.lines.len() => {
                        let mut lines = self.edits.lines.clone();
                        lines[i][end] = to_photo(ends[1]);
                        self.set_lines(lines);
                    }
                    _ => self.add_line(ends.map(to_photo)),
                }
            }
        }
    }

    /// The first line turns the photo, the second and third take out the skew, and a fourth starts
    /// again.
    fn add_line(&mut self, line: Line) {
        let mut lines = if self.edits.lines.len() < 3 { self.edits.lines.clone() } else { Vec::new() };
        lines.push(line);
        self.set_lines(lines);
    }

    fn set_lines(&mut self, lines: Vec<Line>) {
        let Some(size) = self.base else { return };
        self.bad_line = match lines.len() {
            _ if Edits::lines_fit(&lines, size) => None,
            0 | 1 => Some("That line can't be put right. Try one along something else."),
            2 => Some("Those two lines can't both be put right. Try one along something else."),
            _ => Some(match Edits::all_one_way(&lines, size) {
                Some(true) => "With two level lines, the third must be upright, such as a wall or a door.",
                Some(false) => "With two upright lines, the third must be level, such as the floor or the horizon.",
                None => "Those three lines can't all be put right. Try one along something else.",
            }),
        };
        if self.bad_line.is_some() { return; }
        // The lines say how the photo should stand, so an earlier turn doesn't add to them.
        self.edits.straighten = 0.0;
        self.edits.lines = lines;
    }

    pub fn item(&self) -> Option<&PhotoItem> {
        self.item.as_ref()
    }

    #[cfg(test)]
    pub fn camera_line(&self) -> Option<&str> {
        self.camera_line.as_deref()
    }

    pub fn set_camera_line(&mut self, line: Option<String>) {
        self.camera_line = line;
    }

    /// The words on this photo's frame, with its camera settings if they are wanted.
    fn words(&self, frame: &Frame) -> Caption {
        let mut words = frame.caption.clone();
        if frame.style == FrameStyle::Showcase && frame.camera_line {
            let own = std::mem::take(&mut words.lines[0]);
            words.lines = match &self.camera_line {
                Some(camera) => [camera.clone(), own],
                None => [own, String::new()],
            };
        }
        words
    }

    /// Where the photo is in the picture on screen, from 0 to 1.
    #[cfg(test)]
    pub fn shown_inner(&self) -> Option<[f32; 4]> {
        self.shown.as_ref().map(|s| s.inner)
    }

    /// The edits as an exported copy needs them, with every word on the frame written out.
    pub fn edits_for_copy(&self) -> Edits {
        let mut edits = self.edits.clone();
        if let Some(frame) = &mut edits.frame {
            frame.caption = self.words(frame);
            frame.camera_line = false;
        }
        edits
    }

    /// The words on an Instant or Showcase frame.
    fn draw_caption(&self, ui: &Ui, painter: &egui::Painter, drawn: Rect) {
        if self.show_original || self.tool == Tool::Crop || self.wanted().is_none() { return; }
        let Some(frame) = &self.edits.frame else { return };
        // The picture on screen may still be the one from before the frame was chosen.
        let Some(shown) = self.shown.as_ref().filter(|s| s.edits.frame.as_ref().is_some_and(|f| f.style == frame.style)) else { return };
        let Some(spot) = crate::ui::caption_fonts::Spot::on(frame, drawn, shown.inner) else { return };
        crate::ui::caption_fonts::draw(ui.ctx(), painter, spot, &self.words(frame));
    }

    /// Draws the photo as it was on one side of the line, and lets the line be dragged.
    fn draw_split(&mut self, ui: &Ui, painter: &egui::Painter, drawn: Rect, canvas: &egui::Response) {
        // The line stays in reach when the photo is zoomed in.
        let view = drawn.intersect(canvas.rect);
        if self.split == Split::Off || self.clipping.is_some() || self.show_original || self.tool == Tool::Crop || !view.is_positive() {
            (self.on_split, self.split_drag) = (false, false);
            return;
        }
        let down = self.split == Split::Vertical;
        let part = |p: Pos2| if down { (p.x - view.left()) / view.width() } else { (p.y - view.top()) / view.height() };
        let length = if down { view.width() } else { view.height() };
        let near = |at: f32, p: Pos2| ((part(p) - at) * length).abs() <= GRAB && view.expand(GRAB).contains(p);
        if canvas.drag_started_by(egui::PointerButton::Primary) {
            self.split_drag = ui.input(|i| i.pointer.press_origin()).is_some_and(|p| near(self.split_at, p));
        }
        if let Some(p) = canvas.interact_pointer_pos().filter(|_| self.split_drag) {
            self.split_at = part(p).clamp(0.0, 1.0);
        }
        if canvas.drag_stopped() || !ui.input(|i| i.pointer.any_down()) { self.split_drag = false; }
        self.on_split = self.split_drag || canvas.hover_pos().is_some_and(|p| near(self.split_at, p));
        if self.on_split {
            if canvas.double_clicked() { self.split_at = 0.5; }
            ui.ctx().set_cursor_icon(if down { egui::CursorIcon::ResizeHorizontal } else { egui::CursorIcon::ResizeVertical });
        }

        let (mut old, mut new) = (view, view);
        if down {
            old.max.x = egui::lerp(view.x_range(), self.split_at);
            new.min.x = old.max.x;
        } else {
            old.max.y = egui::lerp(view.y_range(), self.split_at);
            new.min.y = old.max.y;
        }
        if let (false, Some(shown), Some((before, geometry))) = (self.wanted().is_none(), &self.shown, &self.before) {
            if *geometry == shown.edits.geometry() {
                let [x0, y0, x1, y1] = shown.inner;
                let photo = Rect::from_min_max(drawn.lerp_inside(Vec2::new(x0, y0)), drawn.lerp_inside(Vec2::new(x1, y1)));
                let side = painter.with_clip_rect(old.intersect(painter.clip_rect()));
                // The frame is an edit too, so it is only on the other side.
                if shown.edits.frame.is_some() { side.rect_filled(drawn, Rounding::ZERO, palette::VIEWER_CANVAS_BG); }
                side.image(before.id(), photo, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
            }
        }

        let (from, to) = if down { (new.left_top(), new.left_bottom()) } else { (new.left_top(), new.right_top()) };
        painter.line_segment([from, to], Stroke::new(4.0_f32, Color32::from_black_alpha(110)));
        painter.line_segment([from, to], Stroke::new(2.0_f32, Color32::WHITE));
        let middle = from + (to - from) / 2.0;
        painter.circle(middle, 13.0, Color32::WHITE, Stroke::new(1.0_f32, Color32::from_black_alpha(110)));
        for way in [-1.0, 1.0] {
            let turn = |along: f32, across: f32| middle + if down { Vec2::new(along * way, across) } else { Vec2::new(across, along * way) };
            painter.add(egui::Shape::convex_polygon(vec![turn(9.0, 0.0), turn(3.5, -4.5), turn(3.5, 4.5)], Color32::from_gray(60), Stroke::NONE));
        }
        for (side, text) in [(old, "Before"), (new, "After")] {
            let words = painter.layout_no_wrap(text.into(), egui::FontId::proportional(12.0), Color32::WHITE);
            let size = words.size() + Vec2::new(14.0, 6.0);
            if side.width() < size.x + 16.0 || side.height() < size.y + 16.0 { continue; }
            let left = if down && text == "After" { side.right() - size.x - 8.0 } else { side.left() + 8.0 };
            let at = Rect::from_min_size(Pos2::new(left, side.top() + 8.0), size);
            painter.rect_filled(at, Rounding::same(4.0), Color32::from_black_alpha(165));
            painter.galley(at.min + Vec2::new(7.0, 3.0), words, Color32::WHITE);
        }
    }

    fn draw_crop(&self, painter: &egui::Painter, area: Rect) {
        let [x0, y0, x1, y1] = self.crop;
        let keep = Rect::from_min_max(area.lerp_inside(Vec2::new(x0, y0)), area.lerp_inside(Vec2::new(x1, y1)));
        let shade = Color32::from_black_alpha(150);
        for r in [
            Rect::from_min_max(area.min, Pos2::new(area.right(), keep.top())),
            Rect::from_min_max(Pos2::new(area.left(), keep.bottom()), area.max),
            Rect::from_min_max(Pos2::new(area.left(), keep.top()), Pos2::new(keep.left(), keep.bottom())),
            Rect::from_min_max(Pos2::new(keep.right(), keep.top()), Pos2::new(area.right(), keep.bottom())),
        ] {
            painter.rect_filled(r, Rounding::ZERO, shade);
        }
        for t in [1.0 / 3.0, 2.0 / 3.0] {
            let line = Stroke::new(1.0_f32, Color32::from_white_alpha(90));
            painter.vline(egui::lerp(keep.x_range(), t), keep.y_range(), line);
            painter.hline(keep.x_range(), egui::lerp(keep.y_range(), t), line);
        }
        painter.rect_stroke(keep, Rounding::ZERO, Stroke::new(1.5_f32, Color32::WHITE));
        for corner in [keep.left_top(), keep.right_top(), keep.left_bottom(), keep.right_bottom()] {
            painter.rect(Rect::from_center_size(corner, Vec2::splat(9.0)), Rounding::same(1.0), Color32::WHITE, Stroke::new(1.0_f32, Color32::from_gray(60)));
        }
    }

    /// Draws the panel. `folder` is where exported copies go.
    pub fn show_panel(&mut self, ui: &mut Ui, folder: &str) -> Option<PanelAction> {
        self.popup_open = ui.memory(|m| m.any_popup_open());
        let done = self.panel(ui, folder);
        if !self.noise_on || !self.is_open(Section::Detail) { (self.noise_view, self.noise_seen) = (None, None); }
        match self.exporting.take() {
            _ if done => Some(PanelAction::Close),
            _ if std::mem::take(&mut self.save_clicked) => Some(PanelAction::Save),
            _ if std::mem::take(&mut self.branch_clicked) => Some(PanelAction::NewVersion),
            _ if std::mem::take(&mut self.restore_clicked) => Some(PanelAction::RestorePicasas),
            edge => edge.map(PanelAction::Export),
        }
    }

    fn panel(&mut self, ui: &mut Ui, folder: &str) -> bool {
        let mut done = false;
        ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
        ui.spacing_mut().slider_width = 170.0;
        ui.horizontal(|ui| {
            ui.label(RichText::new("Edit").size(17.0).strong().color(palette::ALAYOUT_TITLE_TEXT));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                done = ui.button("Done").on_hover_text("Close the Edit panel").clicked();
                let any = self.open.contains(&true);
                ui.add_enabled_ui(any, |ui| {
                    if crate::ui::tree_panel::double_up_button(ui, close_sections_id(), "Close all sections") {
                        self.open = [false; COUNT];
                        self.opened = None;
                        self.tool = Tool::None;
                        ui.data_mut(|d| d.insert_temp(open_id(), self.open));
                    }
                });
            });
        });
        self.notices(ui);
        ui.separator();
        self.straightening = false;
        self.clipping = None;
        if let Some(reason) = &self.failure {
            ui.label(format!("This photo can't be edited: {}", crate::disk_cache::failure_detail(reason)));
            return done;
        }
        if self.base.is_none() {
            ui.horizontal(|ui| { ui.spinner(); ui.label("Getting the photo ready..."); });
            return done;
        }
        self.draw_histogram(ui);
        self.start_choice(ui);
        // The buttons that apply to everything stay at the bottom.
        egui::TopBottomPanel::bottom("photo_editor_buttons").frame(egui::Frame::none().inner_margin(egui::Margin::symmetric(0.0, 6.0)))
            .show_inside(ui, |ui| self.bottom_buttons(ui, folder));
        let looking = self.looking_at_picasas();
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| for (i, (section, title)) in SECTIONS.into_iter().enumerate() {
            if looking { ui.disable(); }
            let in_use = self.in_use(section);
            let top = ui.cursor().min;
            if crate::ui::tree_panel::draw_minimizable_section_header(ui, title, None, self.open[i]) {
                self.open[i] ^= true;
                self.tool = Tool::None;
                self.opened = self.open[i].then_some(section);
                ui.data_mut(|d| d.insert_temp(open_id(), self.open));
            }
            if in_use {
                let wide = ui.fonts(|f| f.layout_no_wrap(title.into(), egui::FontId::proportional(11.0), Color32::BLACK).size().x);
                in_use_dot(ui, top + Vec2::new(19.0 + wide + 9.0, 11.5), 4.0);
            }
            if !self.open[i] { continue; }
            ui.push_id(title, |ui| match section {
                Section::Basic => self.basic_section(ui),
                Section::Light => self.light_section(ui),
                Section::Color => self.color_section(ui),
                Section::Detail => self.detail_section(ui),
                Section::Effects => self.effects_section(ui),
                Section::Frame => self.frame_section(ui),
                Section::Saved => self.saved_section(ui),
                Section::History => self.history_section(ui),
            });
            ui.add_space(6.0);
            if self.opened == Some(section) {
                self.opened = None;
                // All of it if there is room, and its top if not.
                let all = Rect::from_min_max(top, Pos2::new(ui.max_rect().right(), ui.cursor().top()));
                let align = (all.height() > ui.clip_rect().height()).then_some(egui::Align::TOP);
                ui.scroll_to_rect(all, align);
            }
        });
        done
    }

    fn is_open(&self, section: Section) -> bool {
        self.open[section as usize]
    }

    /// Opens one section and closes the rest.
    pub fn show_only(&mut self, section: Section) {
        self.open = [false; COUNT];
        self.open[section as usize] = true;
        self.tool = Tool::None;
    }

    /// Whether anything in a section changes the photo.
    fn in_use(&self, section: Section) -> bool {
        let e = &self.edits;
        let t = e.tune;
        match section {
            Section::Basic => {
                let basic = Edits { tune: Tuning::default(), effects: Default::default(), focus: None, frame: None, camera_start: None, raw_denoise: 0.0, ..e.clone() };
                !basic.is_none()
            }
            Section::Light => [t.exposure, t.contrast, t.highlights, t.shadows, t.whites, t.blacks].iter().any(|v| *v != 0.0),
            Section::Color => [t.temperature, t.tint, t.vibrance, t.saturation].iter().any(|v| *v != 0.0),
            Section::Detail => [t.texture, t.clarity, t.dehaze, t.noise, t.color_noise, e.raw_denoise].iter().any(|v| *v != 0.0) || e.effects[Effect::Sharpen.index()].is_some(),
            Section::Effects => Effect::ALL.iter().any(|effect| effect.is_listed() && e.effects[effect.index()].is_some()),
            Section::Frame => e.frame.is_some(),
            Section::Saved | Section::History => false,
        }
    }

    /// Vertical and Horizontal, for the bar above the photo. It is laid out from the right. A click on
    /// the one in use turns it off.
    pub fn compare_icons(&mut self, ui: &mut Ui) {
        ui.add_enabled_ui(self.tool != Tool::Crop, |ui| for (split, hint) in [
            (Split::Horizontal, "Compare: before above, after below. Drag the line on the photo to move it."),
            (Split::Vertical, "Compare: before on the left, after on the right. Drag the line on the photo to move it."),
        ] {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(28.0, 22.0), Sense::hover());
            let resp = ui.interact(rect, compare_id(split), Sense::click());
            let on = self.split == split;
            let resp = resp.on_hover_text(if on { "Click again to stop comparing" } else { hint });
            let fill = if on { palette::ALIST_SELECTED } else if resp.hovered() { Color32::from_rgb(0x50, 0x55, 0x5E) } else { Color32::from_rgb(0x3B, 0x3F, 0x46) };
            ui.painter().rect_filled(rect, Rounding::same(3.0), fill);
            let page = Rect::from_center_size(rect.center(), Vec2::new(17.0, 13.0));
            let line = Stroke::new(1.5_f32, Color32::WHITE);
            let mut before = page;
            let down = split == Split::Vertical;
            if down { before.max.x = page.center().x; } else { before.max.y = page.center().y; }
            ui.painter().rect_filled(before, Rounding::ZERO, Color32::from_white_alpha(150));
            ui.painter().rect_stroke(page, Rounding::same(1.5), line);
            if down {
                ui.painter().vline(page.center().x, page.expand(2.5).y_range(), line);
            } else {
                ui.painter().hline(page.expand(2.5).x_range(), page.center().y, line);
            }
            if resp.clicked() {
                self.split = if on { Split::Off } else { split };
                self.split_at = 0.5;
                self.original_on = false;
            }
        });
    }

    /// The levels of the picture on screen, from black on the left to white on the right.
    fn draw_histogram(&self, ui: &mut Ui) {
        let edited = self.shown.as_ref().filter(|_| !self.show_original && !self.wanted().is_none());
        let Some(Histogram(bars)) = edited.map(|s| &s.histogram).or(self.histogram.as_ref()) else { return };
        let (area, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 66.0), Sense::hover());
        resp.on_hover_text("Histogram: how much of the photo is dark (left) to light (right), in red, green and blue. It follows your edits.");
        let painter = ui.painter().with_clip_rect(area.intersect(ui.clip_rect()));
        painter.rect_filled(area, Rounding::same(3.0), Color32::from_gray(0x22));
        // Neighbours are averaged, as stretching the tones leaves gaps between them.
        let level = |c: usize, i: usize| {
            let at = |i: usize| bars[c][i.min(HISTOGRAM_BARS - 1)];
            (at(i.saturating_sub(1)) + 2.0 * at(i) + at(i + 1)) / 4.0
        };
        // Pure black and white can be far taller than the rest, so they don't set the scale.
        let top = (0..3).flat_map(|c| (3..HISTOGRAM_BARS - 3).map(move |i| (c, i))).map(|(c, i)| level(c, i)).fold(0.004, f32::max);
        let room = area.shrink2(Vec2::new(2.0, 3.0));
        let wide = room.width() / HISTOGRAM_BARS as f32;
        // One shape, as separate bars would leave hairlines between them.
        let mut shape = egui::Mesh::default();
        for i in 0..HISTOGRAM_BARS {
            let mut heights = [0, 1, 2].map(|c| (c, (level(c, i) / top).min(1.0) * room.height()));
            heights.sort_by(|a, b| a.1.total_cmp(&b.1));
            let left = room.left() + i as f32 * wide;
            let mut color = [215u8; 3];
            let mut from = 0.0;
            // Grey where all three overlap, then the two that are left, then the tallest alone.
            for (c, height) in heights {
                if height > from {
                    let bar = Rect::from_min_max(Pos2::new(left, room.bottom() - height), Pos2::new(left + wide, room.bottom() - from));
                    shape.add_colored_rect(bar, Color32::from_rgb(color[0], color[1], color[2]));
                }
                from = height;
                color[c] = 55;
            }
        }
        painter.add(shape);
    }

    /// What there is to know about this photo's saved edits.
    fn notices(&mut self, ui: &mut Ui) {
        let mut clicked = false;
        let saving = self.saving;
        let mut notice = |title: &str, more: &str, button: Option<(&str, &str)>| {
            egui::Frame::none().fill(Color32::from_rgb(0xFF, 0xF1, 0xC9)).rounding(Rounding::same(4.0))
                .stroke(Stroke::new(1.0_f32, Color32::from_rgb(0xE3, 0xC4, 0x6A)))
                .inner_margin(egui::Margin::symmetric(8.0, 5.0))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(RichText::new(title).strong().size(12.5));
                    ui.add(egui::Label::new(RichText::new(more).size(11.5)).wrap());
                    if let Some((label, hint)) = button {
                        clicked = ui.add_enabled(!saving, egui::Button::new(label)).on_hover_text(hint).clicked();
                    }
                });
        };
        if let Some(problem) = &self.message {
            notice(if self.keeps_itself { "Your edits could not be kept" } else { "The photo was not saved" }, problem, None);
        }
        if self.unreadable {
            notice("Edited in a newer PicCraft", "This version can't read those edits, so it won't save over them. You can still export a copy.", None);
        } else if self.earlier.is_some() {
            notice("Changed by another program", "You are editing the photo as it is now. PicCraft still has the original from before.",
                Some(("Use the Earlier Original", "Edit the photo as it was before the change. If you save, the version there now is kept in the hidden .PicCraft folder.")));
        } else if self.needs_saving && !self.has_changes() {
            notice("The photo's file has changed", "Your earlier edits are still here. Save to show them again.", None);
        } else if self.picasa.is_some() {
            let looking = self.looking_at_picasas();
            let title = if looking { "Showing Picasa's original" } else { "Edited in Picasa" };
            match self.restored.as_ref().and_then(|p| p.file_name()) {
                Some(name) => notice(title, &format!("You restored the untouched original as {}.", name.to_string_lossy()),
                    Some(("Open Restored Original", "Go to that photo, to edit it."))),
                None => {
                    let more = if looking { "The tools are off, as this is only for looking. To edit it, restore it as a photo of its own." }
                        else { "Picasa kept the untouched original. To edit that one, restore it as a photo of its own." };
                    notice(title, more, Some(("Restore Picasa's Original",
                        "Put a copy of the untouched photo beside this one, with _original in its name, and open it. It gets the same tags, stars and caption. This photo and Picasa's own copy stay as they are.")));
                }
            }
        }
        if clicked { if self.earlier.is_some() { self.use_earlier() } else { self.restore_clicked = true } }
    }

    fn save_button(&mut self, ui: &mut Ui) {
        if !self.keeps_itself {
            let label = if self.saving { "Saving..." } else { "Save" };
            let button = egui::Button::new(RichText::new(label).color(Color32::WHITE)).fill(palette::ALIST_SELECTED).min_size(Vec2::new(ui.available_width(), 28.0));
            let can = self.can_save() && !self.saving && self.replay.is_none();
            let hint = "Saves your edits in the photo's file. The original is kept in a hidden folder beside it, so you can change them again or go back.";
            if ui.add_enabled(can, button).on_hover_text(format!("{hint}\n{}", crate::platform::keys("Ctrl+S")))
                .on_disabled_hover_text("There is nothing new to save.").clicked() { self.save_clicked = true; }
        }
        if ui.add_enabled(self.can_branch(), egui::Button::new("Save as New Version").min_size(Vec2::new(ui.available_width(), 24.0)))
            .on_hover_text(if self.keeps_itself { "Makes another look of this photo that starts with these edits, with its own stars, flag and tags. It needs no picture file. This one stays as it is." }
                else { "Keeps these edits as a virtual version beside the photo, with its own stars, flag and tags. It needs no picture file. What was saved here before stays as it is." })
            .on_disabled_hover_text("Versions can't be made of this photo as it is now.").clicked() { self.branch_clicked = true; }
        if self.keeps_itself {
            let hint = if self.is_version() { "A version is virtual: it has no picture file, and the photo it was made from is not changed." }
                else { "They are kept with this photo, and PicCraft shows it with them. The file itself is never changed, so other programs still show it without them. For a copy they can open, use Export Edited Photo." };
            let (words, color) = if self.unreadable { ("These edits can't be kept", palette::TEXT_MUTED) }
                else if self.not_kept.is_some() { ("Your edits could not be kept", Color32::from_rgb(0xB0, 0x20, 0x20)) }
                else { (KEPT, palette::TEXT_MUTED) };
            ui.label(RichText::new(words).size(11.5).color(color)).on_hover_text(hint);
            return;
        }
        let state = if self.has_changes() { UNSAVED } else if self.record.file.is_some() && !does_nothing(&self.kept) { SAVED } else { "" };
        ui.label(RichText::new(state).size(11.5).color(palette::TEXT_MUTED));
    }

    fn export_menu(&mut self, ui: &mut Ui, folder: &str) {
        ui.add_enabled_ui(!self.edits.is_none(), |ui| {
            let label = egui::Button::new("Export Edited Photo")
                .min_size(Vec2::new(ui.available_width(), 26.0));
            let button = egui::menu::menu_custom_button(ui, label, |ui| {
                ui.label(RichText::new(format!("Saves an edited copy in {folder}")).size(11.0).color(palette::TEXT_MUTED));
                ui.label(RichText::new("Longest side").size(11.0).color(palette::TEXT_MUTED));
                let sizes = crate::export::EXPORT_EDGES.iter().map(|&e| (e, crate::export::size_label(e)));
                for (edge, label) in [(crate::export::FULL_SIZE, "100% (full size)".to_string())].into_iter().chain(sizes) {
                    if ui.button(label).clicked() {
                        self.exporting = Some(edge);
                        ui.close_menu();
                    }
                }
            });
            button.response
                .on_hover_text("Save a copy with these edits. A PNG stays a PNG, and everything else, RAW files too, becomes a JPEG.")
                .on_disabled_hover_text("Edit the photo first.");
        });
    }

    fn bottom_buttons(&mut self, ui: &mut Ui, folder: &str) {
        // Buttons and checkboxes grow a little under the pointer, which the panel's edge cut off.
        ui.set_clip_rect(ui.clip_rect().expand2(Vec2::new(4.0, 0.0)));
        let looking = self.looking_at_picasas();
        ui.add_enabled_ui(!looking, |ui| ui.horizontal(|ui| {
            if ui.add_enabled(!self.undo.is_empty(), egui::Button::new("Undo"))
                .on_hover_text(crate::platform::keys("Ctrl+Z")).clicked() { self.step(true); }
            if ui.add_enabled(!self.redo.is_empty(), egui::Button::new("Redo"))
                .on_hover_text(crate::platform::keys("Ctrl+Y")).clicked() { self.step(false); }
            // Where a RAW starts from is not an edit.
            let none = Edits { camera_start: self.edits.camera_start, ..Default::default() };
            if ui.add_enabled(self.edits != none, egui::Button::new("Reset All"))
                .on_hover_text("Remove every edit. Undo brings them back.").clicked()
            {
                self.edits = none;
                self.tool = Tool::None;
            }
        }));
        let on = self.original_on;
        let label = match (on, self.picasa.is_some()) {
            (true, true) => "Showing Picasa's Original",
            (true, false) => "Showing Original",
            (false, true) => "Show Picasa's Original",
            (false, false) => "Show Original",
        };
        let hint = if self.picasa.is_some() {
            "Click to switch between the photo from before Picasa changed it and the edited photo, or hold for a quick look. Key: \\"
        } else {
            "Click to switch between the original and the edited photo, or hold for a quick look. Key: \\"
        };
        let text = RichText::new(label);
        let mut button = egui::Button::new(if on { text.color(Color32::WHITE) } else { text });
        if on { button = button.fill(palette::ALIST_SELECTED); }
        let switch = ui.add(button.sense(Sense::click_and_drag()).min_size(Vec2::new(ui.available_width(), 24.0))).on_hover_text(hint);
        if switch.clicked() { self.original_on ^= true; }
        self.show_original = self.original_on || switch.is_pointer_button_down_on();
        ui.add_enabled_ui(!looking, |ui| {
            self.export_menu(ui, folder);
            self.save_button(ui);
        });
    }

    fn tool_button(&mut self, ui: &mut Ui, tool: Tool, label: &str, hint: &str) {
        let on = self.tool == tool;
        if wide_button(ui, label, on).on_hover_text(hint).clicked() {
            self.tool = if on { Tool::None } else { tool };
            self.crop_shift = Vec2::ZERO;
            if self.tool == Tool::Crop { self.crop = self.edits.crop.unwrap_or([0.0, 0.0, 1.0, 1.0]); }
        }
    }

    fn basic_section(&mut self, ui: &mut Ui) {
        self.tool_button(ui, Tool::Crop, "Crop", "Keep part of the photo. Drag on the photo to choose it.");
        if self.tool == Tool::Crop {
            ui.indent("crop_options", |ui| {
                let before = (self.shape, self.turned);
                egui::ComboBox::from_id_salt("crop_shape").selected_text(SHAPES[self.shape].0).show_ui(ui, |ui| {
                    for (i, (label, _)) in SHAPES.iter().enumerate() { ui.selectable_value(&mut self.shape, i, *label); }
                });
                let can_turn = !matches!(SHAPES[self.shape].1, Shape::Free | Shape::Ratio(1.0, 1.0));
                ui.add_enabled(can_turn, egui::Checkbox::new(&mut self.turned, "Turn the shape on its side"));
                if before != (self.shape, self.turned) { self.fit_crop_to_shape(); }
                ui.horizontal(|ui| {
                    ui.label("Drag moves");
                    for (photo, label, hint) in [(false, "The Crop", "Dragging inside the crop moves it over the photo"), (true, "The Photo", "The crop stays in place, and dragging moves the photo under it")] {
                        if ui.selectable_label(self.crop_moves_photo == photo, label).on_hover_text(hint).clicked() { self.crop_moves_photo = photo; }
                    }
                });
                note(ui, if self.crop_moves_photo {
                    "Drag a corner or edge to make the crop smaller, then drag the photo to where you want it."
                } else {
                    "Drag on the photo to draw a crop. Drag inside it to move it, or a corner to resize it."
                });
                ui.horizontal(|ui| {
                    if ui.button("Apply Crop").on_hover_text("Enter").clicked() { self.apply_crop(); }
                    if ui.button("Cancel").on_hover_text("Esc").clicked() { self.tool = Tool::None; }
                });
            });
        }

        ui.add_space(2.0);
        ui.label("Straighten");
        // One drawn line shows its angle here. Moving the slider then takes over from the line.
        let was = self.edits.angle(self.base.unwrap_or((1, 1)));
        let mut angle = was;
        if was.abs() > 15.0 { self.wide_angle = true; }
        let most = if self.wide_angle { 45.0 } else { 15.0 };
        let slider = ui.add(egui::Slider::new(&mut angle, -most..=most).suffix("°").fixed_decimals(1));
        let reset = reset_on_double_click(ui, &slider, &mut angle, 0.0);
        if reset {
            // All straightening goes, also what two or three lines did, which has no angle to show.
            self.edits.lines.clear();
            self.edits.straighten = 0.0;
            self.bad_line = None;
        }
        self.straightening = slider.dragged() || slider.has_focus();
        if !slider.dragged() && angle.abs() <= 15.0 { self.wide_angle = false; }
        // The slider rounds to a tenth, which alone is not a move.
        if !reset && (angle - was).abs() > 0.051 {
            if self.edits.lines.len() == 1 { self.edits.lines.clear(); }
            self.edits.straighten = angle;
        }
        self.tool_button(ui, Tool::Lines, "Straighten with Lines", "Draw along things in the photo that should be level or upright.");
        if self.tool == Tool::Lines {
            ui.indent("line_options", |ui| {
                let one_way = self.base.and_then(|size| Edits::all_one_way(&self.edits.lines, size));
                note(ui, self.bad_line.unwrap_or(match (self.edits.lines.len(), one_way) {
                    (0, _) => "Drag along something that should be level or upright, such as the horizon or a wall. The photo turns to match.",
                    (1, _) => "Draw a second line to take out the skew too, such as another wall that leans the other way. Drag the end of a line to adjust it.",
                    (2, Some(false)) => "Both lines are upright now. If the photo still slopes, draw a third line along something level, such as the floor. Drag the end of a line to adjust it.",
                    (2, Some(true)) => "Both lines are level now. If the photo still leans, draw a third line along something upright, such as a wall. Drag the end of a line to adjust it.",
                    (2, None) => "Both lines are straight now. If something still leans, draw a third line along it. Drag the end of a line to adjust it.",
                    _ => "All three lines are straight now. Drag the end of a line to adjust it, or draw another to start again.",
                }));
                if !self.edits.lines.is_empty() { note(ui, "To undo the straightening, double-click the Straighten slider."); }
            });
        }

        ui.add_space(4.0);
        self.tool_button(ui, Tool::RedEye, "Red-eye", "Click each red pupil on the photo.");
        if self.tool == Tool::RedEye { self.spot_options(ui, 0, "Click each red pupil. The circle should just cover it."); }
        self.tool_button(ui, Tool::Retouch, "Retouch", "Click a spot or blemish to cover it with a nearby patch.");
        if self.tool == Tool::Retouch { self.spot_options(ui, 1, "Click a spot or blemish. The circle should just cover it. Plain backgrounds work best."); }

        ui.add_space(4.0);
        let both = self.edits.auto_contrast && self.edits.auto_color;
        if wide_button(ui, "Auto Enhance", both).on_hover_text("Auto Contrast and Auto Color together").clicked() {
            (self.edits.auto_contrast, self.edits.auto_color) = (!both, !both);
        }
        if wide_button(ui, "Auto Contrast", self.edits.auto_contrast).on_hover_text("Use the full range from black to white").clicked() {
            self.edits.auto_contrast ^= true;
        }
        if wide_button(ui, "Auto Color", self.edits.auto_color).on_hover_text("Remove a color tint").clicked() {
            self.edits.auto_color ^= true;
        }
    }

    fn spot_options(&mut self, ui: &mut Ui, which: usize, text: &str) {
        ui.indent(("spot_options", which), |ui| {
            note(ui, text);
            ui.horizontal(|ui| {
                ui.label("Size");
                ui.add(egui::Slider::new(&mut self.spot[which], 0.003..=0.06).logarithmic(true).show_value(false));
            });
        });
    }

    fn light_section(&mut self, ui: &mut Ui) {
        let t = &mut self.edits.tune;
        let sliders = [
            (stops(ui, "Exposure", "Darkens or brightens the whole photo, in camera stops. Each stop halves or doubles the light", &mut t.exposure), Some(Clipping::Highlights)),
            (both(ui, "Contrast", "Flatter to the left, stronger to the right", &mut t.contrast), None),
            (both(ui, "Highlights", "Darkens the lighter tones to the left, brightens them to the right", &mut t.highlights), Some(Clipping::Highlights)),
            (both(ui, "Shadows", "Darkens the darker tones to the left, brightens them to the right. Tones lighter than middle gray stay as they are", &mut t.shadows), Some(Clipping::Shadows)),
            (both(ui, "Whites", "Sets how bright the very lightest parts are", &mut t.whites), Some(Clipping::Highlights)),
            (both(ui, "Blacks", "Sets how dark the very darkest parts are", &mut t.blacks), Some(Clipping::Shadows)),
        ];
        let held = |r: &egui::Response| r.dragged() || (r.hovered() && !ui.input(|i| i.pointer.any_down()));
        self.clipping = sliders.iter().find(|(r, _)| held(r)).and_then(|(_, end)| *end).filter(|_| ui.input(|i| i.modifiers.alt));
        if self.demo_clipping { self.clipping = Some(Clipping::Highlights); }
        note(ui, &match self.clipping {
            Some(Clipping::Highlights) => "Clipped highlights: black is fine. White or a color has lost detail.".to_string(),
            Some(Clipping::Shadows) => "Clipped shadows: white is fine. Black or a color has lost detail.".to_string(),
            None => crate::platform::keys("Hold Alt at a slider other than Contrast to see clipping, where detail is lost."),
        });
        reset(ui, "Reset Light", &mut [&mut t.exposure, &mut t.contrast, &mut t.highlights, &mut t.shadows, &mut t.whites, &mut t.blacks]);
    }

    fn color_section(&mut self, ui: &mut Ui) {
        let on = self.tool == Tool::Neutral;
        if wide_button(ui, "Pick a Neutral Gray or White", on)
            .on_hover_text("Then click something in the photo that should be gray or white, such as pavement or a shirt. Temperature and Tint are set to match.").clicked()
        {
            self.tool = if on { Tool::None } else { Tool::Neutral };
            self.bad_gray = false;
        }
        if on {
            note(ui, if self.bad_gray { "That spot is too dark or too bright to tell. Try another." } else { "Click something that should be gray or white." });
        }
        let t = &mut self.edits.tune;
        both(ui, "Temperature", "Cooler to the left, warmer to the right", &mut t.temperature);
        both(ui, "Tint", "Greener to the left, pinker to the right", &mut t.tint);
        both(ui, "Vibrance", "Strengthens weak colors most and goes easy on skin. To the left, colors fade", &mut t.vibrance);
        both(ui, "Saturation", "Weakens all colors to the left, strengthens them to the right", &mut t.saturation);
        reset(ui, "Reset Color", &mut [&mut t.temperature, &mut t.tint, &mut t.vibrance, &mut t.saturation]);
    }

    /// Denoise RAW: a button, then its progress, then how strong it is.
    fn raw_denoise(&mut self, ui: &mut Ui) {
        let raw = matches!(self.item.as_ref().map(|p| &p.source), Some(crate::model::PhotoSource::Disk(path)) if crate::scanner::is_raw_extension(path));
        if !raw { return; }
        if !self.from_sensor() {
            note(ui, "Denoise RAW works on the sensor data. To use it, choose Plain RAW above.");
        } else if let Some(work) = &self.denoising {
            ui.label("Denoising the RAW...");
            ui.horizontal(|ui| {
                ui.add(egui::ProgressBar::new(work.progress.part()).desired_width(ui.available_width() - 70.0).show_percentage());
                if ui.button("Cancel").clicked() { self.edits.raw_denoise = 0.0; }
            });
        } else if self.edits.raw_denoise == 0.0 {
            let button = egui::Button::new("Denoise RAW").min_size(Vec2::new(ui.available_width() - 6.0, 24.0));
            if ui.add_enabled(self.base.is_some(), button).on_hover_text("Measures this photo's noise and takes it out of the sensor data, before colors are made from it. It keeps more detail than the sliders below, and takes several seconds.").clicked() {
                self.edits.raw_denoise = DENOISE;
                self.denoise_failure = None;
            }
        } else {
            amount(ui, "Denoise RAW", "How much of the cleaned picture is mixed in. At 100 all of it is used. Lower, some of the noise stays, for a natural look", &mut self.edits.raw_denoise, 0.01..=1.0, DENOISE);
            if ui.button("Remove Denoise").clicked() { self.edits.raw_denoise = 0.0; }
        }
        if let Some(reason) = &self.denoise_failure { note(ui, reason); }
    }

    /// Something that takes noise out is in use.
    fn less_noise(&self) -> bool {
        self.edits.raw_denoise > 0.0 || crate::noise_reduction::in_use(&self.edits.tune)
    }

    fn detail_section(&mut self, ui: &mut Ui) {
        self.raw_denoise(ui);
        let hint = crate::ui::noise_help::slider_hint(self.from_sensor(), self.edits.raw_denoise > 0.0);
        let t = &mut self.edits.tune;
        amount(ui, "Noise Reduction", &hint, &mut t.noise, 0.0..=1.0, 0.0);
        amount(ui, "Color Noise Reduction", "Takes out random specks and blotches of color, and leaves the detail. About 25 is enough for most photos. Go higher for the blotches in JPEGs from phones and small cameras.\nIt shows most in dark parts. Very high amounts can take the color out of tiny things", &mut t.color_noise, 0.0..=1.0, 0.0);
        self.actual_size(ui);
        self.sharpen(ui);
        let t = &mut self.edits.tune;
        both(ui, "Texture", "Smooths fine detail such as skin to the left, brings it out to the right", &mut t.texture);
        both(ui, "Clarity", "Softens the shapes of things to the left, makes them stand out to the right", &mut t.clarity);
        both(ui, "Dehaze", "Adds haze to the left, clears it to the right", &mut t.dehaze);
        if ui.add_enabled(self.in_use(Section::Detail), egui::Button::new("Reset Detail")).clicked() {
            let t = &mut self.edits.tune;
            (t.texture, t.clarity, t.dehaze, t.noise, t.color_noise) = (0.0, 0.0, 0.0, 0.0, 0.0);
            self.edits.raw_denoise = 0.0;
            self.edits.effects[Effect::Sharpen.index()] = None;
            self.sharpen_off = sharpen_off();
        }
    }

    /// Sharpen is off at 0, and its other two sliders then have nothing to do.
    fn sharpen(&mut self, ui: &mut Ui) {
        let place = Effect::Sharpen.index();
        let was = self.edits.effects[place].unwrap_or(self.sharpen_off);
        let mut now = was;
        let [_, radius, threshold] = Effect::Sharpen.controls() else { return };
        amount(ui, "Sharpen", "Makes edges stand out. About 50 is enough for most photos. Reduce noise first, or the noise is sharpened too", &mut now[0], 0.0..=1.0, 0.0);
        ui.add_enabled_ui(now[0] > 0.0, |ui| {
            amount(ui, "Sharpen Radius", radius.hint, &mut now[1], 0.0..=1.0, radius.start);
            amount(ui, "Sharpen Threshold", threshold.hint, &mut now[2], 0.0..=1.0, threshold.start);
        });
        if now == was { return; }
        // Kept while it is off, so dragging through 0 doesn't lose the other two.
        if now[0] == 0.0 { self.sharpen_off = now; }
        self.edits.effects[place] = (now[0] > 0.0).then_some(now);
    }

    /// Part of the photo at its actual size, where noise can be seen.
    fn actual_size(&mut self, ui: &mut Ui) {
        if !self.noise_on && !self.less_noise() {
            self.noise_on = ui.button("Show Actual Size").on_hover_text("Noise and sharpening hardly show when the whole photo is on screen. This opens a small view of part of it, pixel for pixel.").clicked();
            return;
        }
        self.noise_on = true;
        let (Some(item), rotation) = (self.original.clone(), self.turn()) else { return };
        let photo = (item.key.clone(), rotation);
        let (area, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width() - 6.0, 160.0), Sense::drag());
        let scale = ui.ctx().pixels_per_point();
        let size = [area.width(), area.height()].map(|v| (v * scale).round().max(1.0) as usize);
        let clean = self.clean.clone().filter(|_| self.edits.raw_denoise > 0.0 && !self.show_original && self.from_sensor()).map(|c| (c, self.edits.raw_denoise));
        let (disk, ctx) = (&self.disk, ui.ctx());
        let view = self.noise_view.get_or_insert_with(|| NoiseView::new(disk.clone(), ctx.clone()));
        if let Some(seen) = view.newest() {
            let from = (seen.wanted.photo.key.clone(), seen.wanted.rotation);
            let result = seen.result.map(|(image, whole)| (ctx.load_texture("noise-view", image, egui::TextureOptions::NEAREST), whole));
            self.noise_seen = Some((from, result));
        }
        ui.painter().rect_filled(area, Rounding::ZERO, Color32::from_rgb(0x26, 0x28, 0x2C));
        let words = |text: &str| { ui.painter().text(area.center(), egui::Align2::CENTER_CENTER, text, egui::FontId::proportional(12.0), Color32::from_gray(0xD0)); };
        match self.noise_seen.as_ref().filter(|(from, _)| *from == photo).map(|(_, r)| r) {
            None => words("Opening the full photo..."),
            Some(Err(_)) => words("The full photo can't be opened"),
            Some(Ok((texture, whole))) => {
                // Whole screen pixels, or it would be blurred.
                let shown = texture.size_vec2() / scale;
                let corner = ((area.center() - shown / 2.0).to_vec2() * scale).round() / scale;
                let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
                ui.painter_at(area).image(texture.id(), Rect::from_min_size(corner.to_pos2(), shown), uv, Color32::WHITE);
                if resp.dragged() {
                    let moved = resp.drag_delta() * scale;
                    for (i, by) in [moved.x, moved.y].into_iter().enumerate() {
                        // Stops where the view reaches the photo's edge.
                        let edge = (size[i] as f32 / 2.0 / whole[i] as f32).min(0.5);
                        self.noise_at[i] = (self.noise_at[i].clamp(edge, 1.0 - edge) - by / whole[i] as f32).clamp(edge, 1.0 - edge);
                    }
                }
            }
        }
        let resp = resp.on_hover_text("Actual size, one pixel for each of the photo's. Drag to see another part.\nHold Show Original, below, to see it without these changes.");
        if resp.dragged() { ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing); } else if resp.hovered() { ui.ctx().set_cursor_icon(egui::CursorIcon::Grab); }
        let (tune, sharpen) = if self.show_original { Default::default() } else { (self.edits.tune, self.edits.effects[Effect::Sharpen.index()]) };
        view.want(Wanted { photo: item, rotation, camera: self.edits.camera_start, tune, sharpen, clean, at: self.noise_at, size });
        ui.horizontal(|ui| {
            let on = self.tool == Tool::NoiseSpot;
            if ui.selectable_label(on, "Choose a Spot").on_hover_text("Then click the place on the photo to see at its actual size").clicked() {
                self.tool = if on { Tool::None } else { Tool::NoiseSpot };
            }
            if ui.add_enabled(!self.less_noise(), egui::Button::new("Close View")).on_disabled_hover_text("It stays open while noise reduction is in use").clicked() {
                self.noise_on = false;
                self.tool = Tool::None;
            }
        });
    }

    /// Effects kept under a name, to use on other photos.
    fn saved_section(&mut self, ui: &mut Ui) {
        ui.label(RichText::new("Save these effects").strong());
        note(ui, "Saved effects stay on this computer, ready for any photo. The crop, fixes and frame text are not included.");
        let form = &mut self.save_form;
        ui.add(egui::TextEdit::singleline(&mut form.name).hint_text("Name").char_limit(40).desired_width(ui.available_width() - 16.0));
        let tuned = self.edits.tune != Tuning::default() || self.edits.effects[Effect::Sharpen.index()].is_some();
        let framed = self.edits.frame.is_some();
        ui.add_enabled(tuned, egui::Checkbox::new(&mut form.tuning, "Include the sliders")).on_hover_text("Everything under Light, Color and Detail");
        ui.add_enabled(framed, egui::Checkbox::new(&mut form.frame, "Include the frame"));
        let (tuning, frame) = (form.tuning && tuned, form.frame && framed);
        let something = tuning || frame || Effect::ALL.iter().any(|e| e.is_listed() && self.edits.effects[e.index()].is_some());
        let name = form.name.trim().to_string();
        let label = if self.saved.has(&name) { "Replace Saved" } else { "Save Effects" };
        let hint = if something { "Type a name first" } else { "Turn on an effect first, or include the sliders or a frame" };
        if ui.add_enabled(something && !name.is_empty(), egui::Button::new(label)).on_disabled_hover_text(hint).clicked() {
            form.effects.message = match self.saved.save(SavedEffect::of(&name, &self.edits, tuning, frame)) {
                Ok(()) => { form.name.clear(); format!("Saved {name}.") }
                Err(e) => e,
            };
        }
        ui.separator();
        ui.label(RichText::new("Your saved effects").strong());
        let list: Vec<(String, String)> = self.saved.list().iter().map(|s| (s.name.clone(), s.contents())).collect();
        match name_list(ui, &list, &mut form.effects, "Click to use it in place of the effects that are on. Undo takes it back.") {
            Some(Picked::Use(i)) => self.saved.list()[i].apply(&mut self.edits),
            Some(Picked::Delete(name)) => if let Err(e) = self.saved.delete(&name) { form.effects.message = e; },
            None => {}
        }
    }

    /// One effect's own controls, in place of the list of effects.
    fn effect_controls(&mut self, ui: &mut Ui, i: usize) {
        let effect = Effect::ALL[i];
        let Some(values) = &mut self.edits.effects[i] else { return };
        let (mut back, mut remove) = (false, false);
        ui.horizontal(|ui| {
            back = ui.button("< Effects").on_hover_text("Back to the list. The effect stays on. (Esc)").clicked();
            ui.label(RichText::new(effect.label()).strong().size(14.0));
        });
        ui.add_space(2.0);
        for (value, control) in values.iter_mut().zip(effect.controls()) {
            if control.hue {
                hue_slider(ui, control.label, control.hint, value, control.start);
                continue;
            }
            amount(ui, control.label, control.hint, value, control.least..=1.0, control.start);
        }
        let picked = effect.has_spot() && self.edits.focus.is_some();
        if effect.has_spot() {
            let on = self.tool == Tool::Focus;
            if wide_button(ui, "Pick the Sharp Spot", on).on_hover_text("Then click or drag on the photo. Before that, the middle is sharp.").clicked() {
                self.tool = if on { Tool::None } else { Tool::Focus };
            }
            if on { note(ui, "Click or drag on the photo to choose what stays sharp."); }
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if ui.add_enabled(picked || *values != effect.start(), egui::Button::new("Reset Effect"))
                .on_hover_text("Put this effect's sliders back where they started").clicked() {
                    *values = effect.start();
                    if picked { self.edits.focus = None; }
                }
            remove = ui.button("Remove Effect").on_hover_text("Turn this effect off. Other edits stay.").clicked();
        });
        if remove {
            self.edits.effects[i] = None;
            let others = Effect::ALL.iter().any(|e| e.has_spot() && self.edits.effects[e.index()].is_some());
            if !others { self.edits.focus = None; }
        }
        if back || remove { (self.open_effect, self.tool) = (None, Tool::None); }
    }

    fn effects_section(&mut self, ui: &mut Ui) {
        // Undo can take away the effect whose controls are open.
        self.open_effect = self.open_effect.filter(|i| self.edits.effects[*i].is_some());
        if !self.open_effect.is_some_and(|i| Effect::ALL[i].has_spot()) && self.tool == Tool::Focus { self.tool = Tool::None; }
        if let Some(i) = self.open_effect {
            self.effect_controls(ui, i);
            return;
        }
        ui.horizontal(|ui| {
            for (group, label) in [(Group::Light, "Light"), (Group::Color, "Color"), (Group::Art, "Art")] {
                let in_use = Effect::ALL.iter().any(|e| e.group() == group && self.edits.effects[e.index()].is_some());
                if tab_label(ui, self.group == group, label, in_use).clicked() { self.group = group; }
            }
        });
        let group = self.group;
        let cell = Vec2::new((ui.available_width() - 14.0) / 2.0, 64.0);
        egui::Grid::new("effect_buttons").num_columns(2).spacing([6.0, 6.0]).show(ui, |ui| {
            for (place, effect) in Effect::ALL.iter().filter(|e| e.group() == group).enumerate() {
                let i = effect.index();
                // Warm is no more than a setting of the Color sliders, so it moves them.
                let warm = *effect == Effect::Warm;
                let on = if warm { self.edits.tune.temperature == WARM } else { self.edits.effects[i].is_some() };
                let (rect, resp) = ui.allocate_exact_size(cell, Sense::click());
                let label = Rect::from_min_max(Pos2::new(rect.left(), rect.bottom() - 18.0), rect.max);
                let fill = if on { palette::ALIST_SELECTED } else if resp.hovered() { palette::ALIST_HOVER_SOFT } else { Color32::from_rgb(0xE4, 0xE2, 0xDC) };
                ui.painter().rect_filled(rect, Rounding::same(3.0), fill);
                if let Some(sample) = self.samples.get(i) {
                    let room = Rect::from_min_max(rect.min, Pos2::new(rect.right(), label.top())).shrink(3.0);
                    let at = crate::ui::library_view::fit_rect_inside(room, sample.size_vec2());
                    ui.painter().image(sample.id(), at, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                }
                let color = if on { Color32::WHITE } else { palette::TEXT_PRIMARY };
                ui.painter().text(label.center(), egui::Align2::CENTER_CENTER, effect.label(), egui::FontId::proportional(12.0), color);
                if warm {
                    if resp.on_hover_text(if on { "Click to put Temperature back to 0" } else { "Sets Temperature, under Color, where you can adjust it" }).clicked() {
                        self.edits.tune.temperature = if on { 0.0 } else { WARM };
                    }
                } else if resp.on_hover_text(if on { "This effect is on. Click to adjust or remove it" } else { "Click to add this effect and adjust it" }).clicked() {
                    self.edits.effects[i].get_or_insert(effect.start());
                    self.open_effect = Some(i);
                }
                if on { in_use_dot(ui, rect.right_top() + Vec2::new(-8.0, 8.0), 4.0); }
                if place % 2 == 1 { ui.end_row(); }
            }
        });
    }

    fn frame_section(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            let now = self.edits.frame.as_ref().map(|f| f.style);
            if ui.selectable_label(now.is_none(), "None").clicked() { self.edits.frame = None; }
            for (style, label, hint) in [
                (FrameStyle::Border, "Border", "One or two plain bands, each with its own width and color"),
                (FrameStyle::Mat, "Mat", "Like a framed picture on a wall: a thin colored frame, then a wide cream mat with a cut edge around the photo"),
                (FrameStyle::Instant, "Instant", "A wide lower edge with room for two lines of text"),
                (FrameStyle::Showcase, "Showcase", "A thin line on a softly lit gray background, with the camera settings below the photo"),
            ] {
                if ui.selectable_label(now == Some(style), label).on_hover_text(hint).clicked() && now != Some(style) {
                    let start = new_frame(style);
                    // The width, print size and words stay when trying another style. Showcase uses
                    // the other settings in its own way.
                    self.edits.frame = Some(match self.edits.frame.take() {
                        Some(old) if style == FrameStyle::Showcase || old.style == FrameStyle::Showcase => Frame {
                            size: old.size.or(start.size),
                            turned: old.turned,
                            caption: Caption { lines: old.caption.lines, ..start.caption },
                            ..start
                        },
                        Some(old) => Frame { style, color: start.color, ..old },
                        None => start,
                    });
                }
            }
        });
        self.saved_frames(ui);
        if matches!(self.tool, Tool::FrameColor(_)) {
            note(ui, "Click the color you want on the photo, or press Esc.");
            if self.edits.frame.is_none() { self.tool = Tool::None; }
        }
        let mut pick = None;
        let Some(frame) = &mut self.edits.frame else { return };
        print_size(ui, frame);
        match frame.style {
            FrameStyle::Showcase => {
                ui.label(RichText::new("Text").size(12.5).strong());
                ui.checkbox(&mut frame.camera_line, "Camera Settings")
                    .on_hover_text("Aperture, focal length, shutter speed and ISO, read from the photo");
                if frame.camera_line && self.camera_line.is_none() {
                    note(ui, "This photo doesn't say how it was taken. You can type a line of your own.");
                }
                let hints: &[&str] = if frame.camera_line { &["Your own line"] } else { &["First line", "Second line"] };
                text_settings(ui, &mut frame.caption, hints, 0.25);
                if colors(ui, "Text Color", &mut frame.caption.color) { pick = Some(FramePart::Text); }
                ui.add_space(4.0);
                ui.label(RichText::new("Background and Line").size(12.5).strong());
                amount(ui, "Width", "How wide the background around the photo is", &mut frame.width, 0.0..=1.0, 0.4);
                if colors(ui, "Background", &mut frame.color) { pick = Some(FramePart::Main); }
                amount(ui, "Glow", "How much lighter the background is in the middle", &mut frame.glow, 0.0..=1.0, 0.5);
                ui.add_space(4.0);
                amount(ui, "Line Width", "The thin line around the photo. 0 leaves it out", &mut frame.outer_width, 0.0..=1.0, 0.3);
                if colors(ui, "Line Color", &mut frame.outer_color) { pick = Some(FramePart::Outer); }
            }
            FrameStyle::Mat => {
                amount(ui, "Width", "How wide the frame is", &mut frame.width, 0.0..=1.0, 0.4);
                if colors(ui, "Color", &mut frame.color) { pick = Some(FramePart::Main); }
            }
            FrameStyle::Border => {
                ui.label(RichText::new("Inner Frame").size(12.5).strong());
                amount(ui, "Inner Width", "How wide the frame beside the photo is", &mut frame.width, 0.0..=1.0, 0.4);
                if colors(ui, "Inner Color", &mut frame.color) { pick = Some(FramePart::Main); }
                ui.add_space(4.0);
                ui.label(RichText::new("Outer Frame").size(12.5).strong());
                amount(ui, "Outer Width", "How wide the frame around it is. 0 leaves it out", &mut frame.outer_width, 0.0..=1.0, 0.0);
                if colors(ui, "Outer Color", &mut frame.outer_color) { pick = Some(FramePart::Outer); }
            }
            FrameStyle::Instant => {
                amount(ui, "Width", "How wide the frame is", &mut frame.width, 0.0..=1.0, 0.4);
                if colors(ui, "Color", &mut frame.color) { pick = Some(FramePart::Main); }
                ui.add_space(4.0);
                ui.label(RichText::new("Text").size(12.5).strong());
                text_settings(ui, &mut frame.caption, &["First line", "Second line"], 0.4);
                if colors(ui, "Text Color", &mut frame.caption.color) { pick = Some(FramePart::Text); }
            }
        }
        if let Some(part) = pick { (self.tool, self.original_on) = (Tool::FrameColor(part), false); }
    }

    /// Frames kept under a name, above the controls of the one in use.
    fn saved_frames(&mut self, ui: &mut Ui) {
        if self.saved.frames().is_empty() && self.edits.frame.is_none() { return; }
        let form = &mut self.save_form;
        egui::CollapsingHeader::new("Saved Frames").id_salt("saved_frames").show(ui, |ui| {
            if let Some(frame) = &self.edits.frame {
                let name = form.frame_name.trim().to_string();
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut form.frame_name).hint_text("Frame name").char_limit(40).desired_width(110.0));
                    let label = if self.saved.has_frame(&name) { "Replace" } else { "Save Frame" };
                    if ui.add_enabled(!name.is_empty(), egui::Button::new(label))
                        .on_hover_text("Keep this frame to use on other photos. The words on it are not included.")
                        .on_disabled_hover_text("Type a name first").clicked()
                    {
                        form.frames.message = match self.saved.save_frame(&name, frame) {
                            Ok(()) => { form.frame_name.clear(); format!("Saved {name}.") }
                            Err(e) => e,
                        };
                    }
                });
            }
            let list: Vec<(String, String)> = self.saved.frames().iter().map(|s| (s.name.clone(), format!("{:?}", s.frame.style))).collect();
            match name_list(ui, &list, &mut form.frames, "Click to put this frame on. Other edits stay.") {
                Some(Picked::Use(i)) => use_frame(&self.saved.frames()[i].frame, &mut self.edits),
                Some(Picked::Delete(name)) => if let Err(e) = self.saved.delete_frame(&name) { form.frames.message = e; },
                None => {}
            }
        });
        ui.add_space(4.0);
    }

    /// For the release screenshots.
    pub fn show_for_demo(&mut self, shot: &str) {
        let start = |e: Effect| Some(e.start());
        match shot {
            "edit-crop" => {
                self.shape = 2;
                self.fit_crop_to_shape();
                self.tool = Tool::Crop;
            }
            "edit-clipping" => {
                self.show_only(Section::Light);
                self.edits.tune.exposure = 1.1;
                self.demo_clipping = true;
            }
            "edit-lines" => {
                self.tool = Tool::Lines;
                self.edits.lines = vec![[[0.3, 0.1], [0.24, 0.9]], [[0.7, 0.1], [0.76, 0.9]]];
            }
            // Two sides and the floor of Glass_Wall.jpg, which was made for this.
            "edit-lines-three" | "edit-lines-after" => {
                self.show_only(Section::Basic);
                if shot.ends_with("three") { self.tool = Tool::Lines; }
                self.edits.lines = vec![[[0.2869, 0.2367], [0.2335, 0.8107]], [[0.664, 0.1678], [0.8091, 0.7055]], [[0.2335, 0.8107], [0.8091, 0.7055]]];
            }
            "edit-photo" => self.show_only(Section::Basic),
            "edit-closed" => self.open = [false; 8],
            "edit-split" => {
                self.show_only(Section::Effects);
                self.edits.tune.shadows = 0.35;
                self.edits.effects[Effect::BlackWhite.index()] = Some([0.5, 0.0, -0.6, 0.35, 1.0]);
                self.open_effect = Some(Effect::BlackWhite.index());
                self.split = Split::Vertical;
            }
            "edit-tuning" => {
                self.open = [false, true, true, false, false, false, false, false];
                self.edits.tune = Tuning { exposure: 0.35, contrast: 0.3, highlights: -0.3, shadows: 0.25, vibrance: 0.45, clarity: 0.4, ..Default::default() };
            }
            "edit-raw" => self.show_only(Section::Light),
            "edit-raw-source" => {
                self.show_only(Section::Light);
                self.edits.camera_start = Some(true);
                (self.edits.tune.exposure, self.edits.tune.shadows) = (0.25, 0.3);
            }
            "edit-history" | "edit-unsaved" => {
                self.show_only(Section::History);
                self.opened = Some(Section::History);
                let steps: [fn(&mut Edits); 6] = [
                    |e| e.auto_contrast = true, |e| e.tune.exposure = 0.25, |e| e.tune.shadows = 0.3, |e| e.tune.vibrance = 0.35,
                    |e| e.crop = Some([0.06, 0.1, 0.94, 0.92]), |e| e.effects[Effect::Vignette.index()] = Some(Effect::Vignette.start()),
                ];
                for (i, step) in steps.into_iter().enumerate() {
                    step(&mut self.edits);
                    self.settle();
                    if i == 4 { self.kept = self.edits.clone(); }
                }
                self.record = Record::for_demo();
            }
            "edit-denoise" => {
                self.show_only(Section::Detail);
                self.noise_on = true;
                self.noise_at = [0.4, 0.55];
                self.split = Split::Vertical;
                self.edits.raw_denoise = 1.0;
            }
            "edit-noise" => {
                self.show_only(Section::Detail);
                self.edits.tune = Tuning { noise: 0.5, color_noise: 0.5, ..Default::default() };
                self.noise_at = [0.3, 0.52];
            }
            "edit-sharpen" => {
                self.show_only(Section::Detail);
                self.split = Split::Vertical;
                self.edits.effects[Effect::Sharpen.index()] = Some([0.7, 0.25, 0.1, 0.0, 0.0]);
            }
            "edit-frame" => {
                self.show_only(Section::Frame);
                let mut frame = new_frame(FrameStyle::Instant);
                frame.caption.lines = ["Sunrise over the hills".into(), "First morning, July 2024".into()];
                self.edits.frame = Some(frame);
            }
            "edit-showcase" => {
                self.show_only(Section::Frame);
                self.edits.crop = Some([0.0, 0.22, 1.0, 0.78]);
                self.edits.frame = Some(new_frame(FrameStyle::Showcase));
            }
            "edit-showcase-two" => {
                self.show_only(Section::Frame);
                let mut frame = new_frame(FrameStyle::Showcase);
                (frame.camera_line, frame.caption.lines) = (false, ["\u{192}4 | 50mm | 1/50 sec | ISO 250".into(), "Sample Gallery, March 2019".into()]);
                self.edits.frame = Some(frame);
            }
            "edit-border" => {
                self.show_only(Section::Frame);
                self.edits.frame = Some(Frame { width: 0.15, color: [0xF7, 0xF5, 0xEF], outer_width: 0.5, outer_color: [0x24, 0x3B, 0x55], ..new_frame(FrameStyle::Border) });
            }
            "edit-focus" => {
                self.show_only(Section::Effects);
                self.edits.effects[Effect::SoftFocus.index()] = Some([1.0, 0.7, 0.35, 0.0, 0.0]);
                self.edits.focus = Some([0.68, 0.34]);
                self.open_effect = Some(Effect::SoftFocus.index());
                self.tool = Tool::Focus;
            }
            "edit-toy" => {
                self.show_only(Section::Effects);
                self.group = Group::Art;
                self.edits.effects[Effect::ToyCamera.index()] = Some(Effect::ToyCamera.start());
                self.open_effect = Some(Effect::ToyCamera.index());
            }
            "edit-saved" => {
                self.show_only(Section::Saved);
                for effect in [Effect::Sepia, Effect::Vignette, Effect::Grain] { self.edits.effects[effect.index()] = start(effect); }
                for name in ["Old postcard", "Soft portrait", "Stormy black and white"] {
                    let _ = self.saved.save(SavedEffect::of(name, &self.edits, false, false));
                }
            }
            _ => {
                self.show_only(Section::Effects);
                self.edits.tune.shadows = 0.2;
                self.group = if shot == "edit-art" { Group::Art } else { Group::Color };
                for effect in [Effect::Sepia, Effect::Vignette] { self.edits.effects[effect.index()] = start(effect); }
                self.edits.frame = Some(Frame { width: 0.45, ..new_frame(FrameStyle::Mat) });
            }
        }
    }
}

fn sharpen_off() -> Values {
    let mut values = Effect::Sharpen.start();
    values[0] = 0.0;
    values
}

/// Saved names to click, each with a delete button that asks again.
fn name_list(ui: &mut Ui, list: &[(String, String)], state: &mut NameList, hint: &str) -> Option<Picked> {
    let mut picked = None;
    if !state.message.is_empty() { note(ui, &state.message); }
    if list.is_empty() { note(ui, "None yet."); }
    for (i, (name, about)) in list.iter().enumerate() {
        ui.horizontal(|ui| {
            let asking = state.deleting.as_ref() == Some(name);
            let room = ui.available_width() - if asking { 122.0 } else { 34.0 };
            let button = egui::Button::new(name).truncate().min_size(Vec2::new(room, 24.0));
            if ui.add_sized(Vec2::new(room, 24.0), button).on_hover_text(format!("{about}\n{hint}")).clicked() {
                state.message = format!("Using {name}.");
                picked = Some(Picked::Use(i));
            }
            if asking {
                if ui.button("Delete").clicked() {
                    state.message = format!("Deleted {name}.");
                    state.deleting = None;
                    picked = Some(Picked::Delete(name.clone()));
                }
                if ui.button("Keep").clicked() { state.deleting = None; }
            } else if ui.button("x").on_hover_text("Delete this from the list").clicked() {
                state.deleting = Some(name.clone());
            }
        });
    }
    picked
}

/// Double-clicking a slider puts it back where it starts. The number box beside it is left out, as
/// a double-click there selects the number.
/// Returns whether it did.
fn reset_on_double_click(ui: &Ui, slider: &egui::Response, value: &mut f32, start: f32) -> bool {
    let track = Rect::from_min_size(slider.rect.min, Vec2::new(ui.spacing().slider_width, slider.rect.height()));
    let on = slider.enabled() && ui.input(|i| i.pointer.button_double_clicked(egui::PointerButton::Primary) && i.pointer.interact_pos().is_some_and(|p| track.contains(p)));
    let on = on && ui.clip_rect().intersects(track) && slider.contains_pointer();
    if on { *value = start; }
    on
}

fn note(ui: &mut Ui, text: &str) {
    ui.add(egui::Label::new(RichText::new(text).size(11.5).color(palette::TEXT_MUTED)).wrap());
}

fn wide_button(ui: &mut Ui, label: &str, on: bool) -> egui::Response {
    let width = ui.available_width() - 6.0;
    let text = RichText::new(label);
    let button = if on {
        egui::Button::new(text.color(Color32::WHITE)).fill(palette::ALIST_SELECTED)
    } else {
        egui::Button::new(text)
    };
    ui.add(button.min_size(Vec2::new(width, 26.0)))
}

/// Shows that something behind a tab or button is in use.
fn in_use_dot(ui: &Ui, at: Pos2, radius: f32) {
    ui.painter().circle(at, radius, Color32::from_rgb(0xE8, 0x7A, 0x1D), Stroke::new(1.0_f32, Color32::WHITE));
}

fn tab_label(ui: &mut Ui, selected: bool, label: &str, in_use: bool) -> egui::Response {
    let tab = ui.selectable_label(selected, label);
    if in_use { in_use_dot(ui, tab.rect.right_top() + Vec2::new(-2.0, 3.0), 3.5); }
    if in_use { tab.on_hover_text("The dot means that something here is in use.") } else { tab }
}

/// A slider around the rainbow, with the colour it is on beside its name.
fn hue_slider(ui: &mut Ui, label: &str, hint: &str, value: &mut f32, start: f32) {
    ui.horizontal(|ui| {
        ui.label(label).on_hover_text(hint);
        let (rect, _) = ui.allocate_exact_size(Vec2::new(26.0, 12.0), Sense::hover());
        let [r, g, b] = crate::photo_edit::hue_color(*value, 0.75, 0.9).map(|v| (v * 255.0) as u8);
        ui.painter().rect_filled(rect, Rounding::same(3.0), Color32::from_rgb(r, g, b));
    });
    let slider = ui.add(egui::Slider::new(value, 0.0..=1.0).show_value(false)).on_hover_text(hint);
    reset_on_double_click(ui, &slider, value, start);
}

/// The shape of the whole picture, for a print.
fn print_size(ui: &mut Ui, frame: &mut Frame) {
    ui.horizontal(|ui| {
        ui.label("Print Size");
        let now = PRINTS.iter().find(|(_, size)| *size == frame.size).map_or("Other", |(name, _)| name);
        egui::ComboBox::from_id_salt("print_size").width(130.0).selected_text(now).show_ui(ui, |ui| {
            for (name, size) in PRINTS { ui.selectable_value(&mut frame.size, size, name); }
        }).response.on_hover_text("Makes the frame wider or taller until an exported copy has the shape of this print, in inches. The photo isn't cropped");
        if frame.size.is_some() {
            ui.checkbox(&mut frame.turned, "Turn").on_hover_text("The print stands or lies like the photo. This turns it the other way");
        }
    });
    ui.add_space(4.0);
}

fn text_settings(ui: &mut Ui, words: &mut Caption, hints: &[&str], start: f32) {
    for (line, hint) in words.lines.iter_mut().zip(hints) {
        ui.add(egui::TextEdit::singleline(line).hint_text(*hint).char_limit(60).desired_width(ui.available_width() - 16.0));
    }
    ui.horizontal(|ui| {
        ui.label("Font");
        egui::ComboBox::from_id_salt("caption_font").width(150.0).selected_text(words.font.as_str()).show_ui(ui, |ui| {
            for name in crate::ui::caption_fonts::names() { ui.selectable_value(&mut words.font, name.to_string(), *name); }
        });
    });
    amount(ui, "Text Size", "Long lines are made smaller to fit", &mut words.size, 0.0..=1.0, start);
}

fn new_frame(style: FrameStyle) -> Frame {
    if style == FrameStyle::Showcase {
        let caption = Caption { lines: Default::default(), font: crate::ui::caption_fonts::plain_name().into(), size: 0.25, color: [255; 3] };
        return Frame {
            style, width: 0.4, color: [41; 3], outer_width: 0.3, outer_color: [255; 3], caption,
            size: Some([4.0, 6.0]), turned: false, glow: 0.5, camera_line: true,
        };
    }
    let color = match style {
        FrameStyle::Border => [0x1E; 3],
        FrameStyle::Mat => [0x3A, 0x2A, 0x20],
        FrameStyle::Instant | FrameStyle::Showcase => [0xF7, 0xF5, 0xEF],
    };
    let font = crate::ui::caption_fonts::names()[0].to_string();
    let caption = Caption { lines: Default::default(), font, size: 0.4, color: [0x2B, 0x2B, 0x33] };
    Frame { style, width: 0.4, color, outer_width: 0.0, outer_color: [0xF7, 0xF5, 0xEF], caption, ..Default::default() }
}

/// The colour at a place from 0 to 1 across and down, evened out over a few pixels.
fn color_at(image: &ColorImage, at: [f32; 2]) -> [u8; 3] {
    let [w, h] = image.size;
    let (x, y) = ((at[0] * w as f32) as usize, (at[1] * h as f32) as usize);
    let (mut sum, mut count) = ([0u32; 3], 0);
    for y in y.saturating_sub(1)..(y + 2).min(h) {
        for x in x.saturating_sub(1)..(x + 2).min(w) {
            let p = image.pixels[y * w + x];
            for (s, v) in sum.iter_mut().zip([p.r(), p.g(), p.b()]) { *s += u32::from(v); }
            count += 1;
        }
    }
    sum.map(|s| ((s + count / 2) / count.max(1)) as u8)
}

/// A few colours to click, and a button for any other. Returns whether to pick one from the photo.
fn colors(ui: &mut Ui, label: &str, chosen: &mut [u8; 3]) -> bool {
    ui.label(label);
    ui.horizontal(|ui| {
        for color in [[0x1E; 3], [0xF7, 0xF5, 0xEF], [0x8A; 3], [0x3A, 0x2A, 0x20], [0x24, 0x3B, 0x55]] {
            let (rect, resp) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::click());
            let edge = if *chosen == color { Stroke::new(2.5_f32, palette::THUMB_SEL_OUTER) } else { Stroke::new(1.0_f32, Color32::from_gray(0x90)) };
            ui.painter().rect(rect.shrink(1.0), Rounding::same(3.0), Color32::from_rgb(color[0], color[1], color[2]), edge);
            if resp.clicked() { *chosen = color; }
        }
        ui.add_space(4.0);
        crate::ui::color_button::color_button(ui, chosen, true)
    }).inner
}


fn open_id() -> egui::Id {
    egui::Id::new("edit_panel_sections")
}

/// A slider from -100 to 100.
fn both(ui: &mut Ui, label: &str, hint: &str, value: &mut f32) -> egui::Response {
    amount(ui, label, hint, value, -1.0..=1.0, 0.0)
}

/// Exposure for a place on its slider, from -1 to 1. Halfway is half a stop, which leaves room for small
/// changes, and the ends still go all the way.
fn stops_at(place: f32) -> f32 {
    MOST_STOPS * place * (0.1 + 0.9 * place * place)
}

/// The other way round.
fn place_of(stops: f32) -> f32 {
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..24 {
        let middle = (low + high) / 2.0;
        if stops_at(middle) < stops.abs() { low = middle } else { high = middle }
    }
    if stops == 0.0 { 0.0 } else { high * stops.signum() }
}

fn stops(ui: &mut Ui, label: &str, hint: &str, value: &mut f32) -> egui::Response {
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 1.0;
        ui.label(label).on_hover_text(hint);
        // The slider's own place, from -1 to 1. Typing in its box still takes stops.
        let was = place_of(*value);
        let mut place = was;
        let slider = ui.add(egui::Slider::new(&mut place, -1.0..=1.0).smart_aim(false).custom_formatter(|v, _| {
            let v = stops_at(v as f32);
            if v.abs() < 0.005 { "0.00".into() } else { format!("{v:+.2}") }
        }).custom_parser(|text| Some(f64::from(place_of(text.trim().trim_start_matches('+').parse().ok()?)))))
            .on_hover_text(format!("{hint}\nDouble-click to reset"));
        if place != was { *value = (stops_at(place) * 100.0).round() / 100.0; }
        reset_on_double_click(ui, &slider, value, 0.0);
        slider
    }).inner
}

fn reset(ui: &mut Ui, label: &str, values: &mut [&mut f32]) {
    if ui.add_enabled(values.iter().any(|v| **v != 0.0), egui::Button::new(label)).clicked() {
        for v in values { **v = 0.0; }
    }
}

/// A slider shown as a percentage, close under its name.
fn amount(ui: &mut Ui, label: &str, hint: &str, value: &mut f32, range: std::ops::RangeInclusive<f32>, start: f32) -> egui::Response {
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 1.0;
        ui.label(label).on_hover_text(hint);
        let slider = ui.add(egui::Slider::new(value, range)
            .custom_formatter(|v, _| format!("{:.0}", v * 100.0))
            .custom_parser(|s| s.trim().parse::<f64>().ok().map(|v| v / 100.0)))
            .on_hover_text(format!("{hint}\nDouble-click to reset"));
        reset_on_double_click(ui, &slider, value, start);
        slider
    }).inner
}

struct Job {
    photo: PhotoItem,
    rotation: u8,
    edits: Edits,
    /// The first request since the photo came on screen: send its samples and histogram.
    open: bool,
    /// Send the photo before the edits too, unless it was sent already.
    before: bool,
    /// The RAW without its noise, to mix in.
    clean: Option<Arc<CleanRaw>>,
    /// The photo's file has edits in it, so send its original too.
    separate: bool,
}

enum Work {
    Opened { size: (usize, usize), small: Pixels, samples: Vec<ColorImage>, histogram: Histogram, start: Option<bool>, from_camera: Option<(bool, [u32; 2])>, sensor: SensorData, scale: f32, whole: Option<ColorImage> },
    Edited { image: ColorImage, edits: Edits, inner: [f32; 4], histogram: Histogram, before: Option<ColorImage>, clean: bool },
}

struct Done {
    photo: (String, u8),
    result: Result<Work, String>,
}

#[derive(Default)]
struct Waiting {
    job: Option<Job>,
    closed: bool,
}

impl Waiting {
    /// Replaces the request that waits, but still opens the photo if that one would have.
    fn put(&mut self, mut job: Job) {
        if let Some(old) = &self.job {
            job.open |= old.open && old.photo.key == job.photo.key && old.rotation == job.rotation;
        }
        self.job = Some(job);
    }
}

/// Edits on its own thread. Only the newest request is kept, so a dragged slider never queues up.
struct Worker {
    waiting: Arc<(Mutex<Waiting>, Condvar)>,
    done: mpsc::Receiver<Done>,
}

impl Worker {
    fn new(disk: Arc<DiskCache>, ctx: egui::Context) -> Self {
        let waiting = Arc::new((Mutex::new(Waiting::default()), Condvar::new()));
        let (tx, done) = mpsc::channel();
        let shared = waiting.clone();
        std::thread::spawn(move || {
            let mut open: Option<((String, u8, Option<bool>), Opened)> = None;
            // The photo with less noise, and the three sliders it was made with.
            let mut clean: Option<([f32; 3], Pixels)> = None;
            // The cleaned RAW, at the size being edited.
            let mut from_raw: Option<(Arc<CleanRaw>, Pixels)> = None;
            // How the last "before" picture sent was straightened and cropped.
            let mut before_sent: Option<Edits> = None;
            loop {
                let job = {
                    let (lock, ready) = &*shared;
                    let mut state = lock.lock().unwrap_or_else(|e| e.into_inner());
                    loop {
                        if state.closed { return; }
                        if let Some(job) = state.job.take() { break job; }
                        state = ready.wait(state).unwrap_or_else(|e| e.into_inner());
                    }
                };
                let photo = (job.photo.key.clone(), job.rotation);
                let send = |result| {
                    let sent = tx.send(Done { photo: photo.clone(), result }).is_ok();
                    ctx.request_repaint();
                    sent
                };
                let start = job.edits.camera_start;
                let key = (photo.0.clone(), photo.1, start);
                let fresh = open.as_ref().is_none_or(|(k, _)| *k != key);
                if fresh {
                    (open, clean, from_raw) = (None, None, None);
                    match open_photo(&disk, &job) {
                        Err(reason) => { if !send(Err(reason)) { return; } continue; }
                        Ok(opened) => open = Some((key, opened)),
                    }
                }
                let Some((_, Opened { pixels, to_srgb, scale, from_camera, sensor })) = &open else { continue };
                let to_image = |pixels: &Pixels| crate::color_profile::on_screen([pixels.w, pixels.h], pixels.to_rgb8(), to_srgb.as_deref());
                // Also when coming straight back to a photo that is still open here.
                if job.open || fresh {
                    before_sent = None;
                    let small = pixels.shrink(SMALL_EDGE);
                    let samples = Effect::ALL.iter().enumerate().map(|(i, effect)| {
                        let mut e = Edits::default();
                        if *effect == Effect::Warm { e.tune.temperature = WARM; } else { e.effects[i] = Some(effect.start()); }
                        to_image(&render(&small, &e).pixels)
                    }).collect();
                    let opened = Work::Opened { size: (pixels.w, pixels.h), small, samples, histogram: Histogram::of(pixels), start, from_camera: *from_camera, sensor: *sensor, scale: *scale, whole: job.separate.then(|| to_image(pixels)) };
                    if !send(Ok(opened)) { return; }
                }
                if job.edits.is_none() { continue; }
                let tune = &job.edits.tune;
                let mixed = if job.clean.is_some() { job.edits.raw_denoise } else { 0.0 };
                let sliders = [tune.noise, tune.color_noise, mixed];
                if let Some(raw) = &job.clean {
                    if from_raw.as_ref().is_none_or(|(c, _)| !Arc::ptr_eq(c, raw)) {
                        let image = disk.clean_copy(&PhotoDescriptor::from_item(&job.photo), job.rotation, &raw.image, [pixels.w, pixels.h]);
                        from_raw = Some((raw.clone(), to_pixels(image)));
                    }
                }
                if sliders == [0.0; 3] {
                    clean = None;
                } else if clean.as_ref().is_none_or(|(made, _)| *made != sliders) {
                    let start = from_raw.as_ref().filter(|_| mixed > 0.0).map(|(_, c)| pixels.toward(c, mixed));
                    clean = Some((sliders, crate::noise_reduction::reduce(start.as_ref().unwrap_or(pixels), tune, *scale, None)));
                }
                let out = render(clean.as_ref().map_or(pixels, |(_, p)| p), &job.edits);
                let geometry = job.edits.geometry();
                let before = (job.before && before_sent.as_ref() != Some(&geometry))
                    .then(|| to_image(&render(pixels, &geometry).pixels));
                if before.is_some() { before_sent = Some(geometry); }
                let work = Work::Edited { image: to_image(&out.pixels), edits: job.edits, inner: out.inner, histogram: out.histogram, before, clean: job.clean.is_some() };
                if !send(Ok(work)) { return; }
            }
        });
        Self { waiting, done }
    }

    fn ask(&self, job: Job) {
        let (lock, ready) = &*self.waiting;
        lock.lock().unwrap_or_else(|e| e.into_inner()).put(job);
        ready.notify_one();
    }

    fn finished(&self) -> Vec<Done> {
        self.done.try_iter().collect()
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        let (lock, ready) = &*self.waiting;
        lock.lock().unwrap_or_else(|e| e.into_inner()).closed = true;
        ready.notify_one();
    }
}

struct Opened {
    /// The preview-size copy.
    /// It is in the photo's own colors, like the file that is saved.
    pixels: Pixels,
    /// Turns those colors into the screen's, unless they are the same.
    to_srgb: Option<Arc<ToSrgb>>,
    /// How many pixels it has for each of the photo's.
    scale: f32,
    /// For a RAW started one way or the other: whether it is the camera's picture, and its full size.
    from_camera: Option<(bool, [u32; 2])>,
    sensor: SensorData,
}

fn to_pixels(image: ColorImage) -> Pixels {
    Pixels::from_rgba(image.size[0], image.size[1], image.pixels.iter().map(|p| p.to_array()))
}

fn open_photo(disk: &DiskCache, job: &Job) -> Result<Opened, String> {
    let camera = job.edits.camera_start;
    let crate::model::PhotoSource::Disk(path) = &job.photo.source;
    let to_srgb = crate::disk_cache::own_colors(path);
    // The cached preview is in the screen's colors.
    if camera.is_some() || job.separate || to_srgb.is_some() {
        let (image, (w, h), from_camera) = disk.raw_start(&PhotoDescriptor::from_item(&job.photo), job.rotation, camera).map_err(|e| e.message().to_string())?;
        if image.size.contains(&0) { return Err("The picture is empty".into()); }
        let scale = (image.size[0].max(image.size[1]) as f32 / w.max(h).max(1) as f32).min(1.0);
        let size = if job.rotation % 2 == 1 { [h, w] } else { [w, h] };
        let raw = crate::scanner::is_raw_extension(path);
        // Where the camera's picture came although the sensor data was asked for, there is none to read.
        let sensor = match if raw && from_camera { sensor_data(path) } else { SensorData::Readable } {
            SensorData::Readable if raw && from_camera && camera == Some(false) => SensorData::Unreadable,
            sensor => sensor,
        };
        return Ok(Opened { pixels: to_pixels(image), to_srgb, scale, from_camera: raw.then_some((from_camera, size)), sensor });
    }
    let artifact = disk
        .load_or_generate(&PhotoDescriptor::from_item(&job.photo), ImageTier::Preview, job.rotation, true)
        .map_err(|e| e.message().to_string())?;
    let image = artifact.image.ok_or("The picture could not be read")?;
    let [w, h] = image.size;
    if w == 0 || h == 0 { return Err("The picture is empty".into()); }
    let scale = artifact.original_dims.map_or(1.0, |(ow, oh)| w.max(h) as f32 / ow.max(oh).max(1) as f32).min(1.0);
    Ok(Opened { pixels: to_pixels(image), to_srgb, scale, from_camera: None, sensor: SensorData::Readable })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_edit_does_not_replace_the_request_for_the_original() {
        let job = |name: &str, rotation, open| Job {
            photo: crate::scanner::scanned_photo(name.into(), None), rotation, edits: Edits::default(), open, before: false, clean: None, separate: true,
        };
        let mut waiting = Waiting::default();
        waiting.put(job("a.jpg", 0, true));
        // Still there however many changes follow.
        for _ in 0..3 { waiting.put(job("a.jpg", 0, false)); }
        assert!(waiting.job.take().unwrap().open);
        waiting.put(job("a.jpg", 0, false));
        assert!(!waiting.job.take().unwrap().open, "asked for only once");
        // Not for another photo, or after a turn.
        for (name, rotation) in [("b.jpg", 0), ("a.jpg", 1)] {
            waiting.put(job("a.jpg", 0, true));
            waiting.put(job(name, rotation, false));
            assert!(!waiting.job.take().unwrap().open);
        }
    }

    #[test]
    fn exposure_moves_gently_near_its_middle() {
        assert!((stops_at(0.5) - 0.4875).abs() < 1e-6 && (stops_at(-1.0) + MOST_STOPS).abs() < 1e-6);
        // A tenth of the way was half a stop when the slider was even.
        assert!(stops_at(0.1) < 0.05);
        for stops in [-3.0, -1.25, -0.05, 0.0, 0.01, 0.35, 2.0, 3.0] {
            assert!((stops_at(place_of(stops)) - stops).abs() < 1e-3, "{stops}");
        }
    }
}
