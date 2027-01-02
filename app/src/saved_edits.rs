//! Saving what was done in the Edit panel, so that nothing is ever lost.
//!
//! A JPEG or PNG is saved in its own file. The untouched original goes into the hidden folder
//! `.PicCraft` beside it first, and every later save starts from that original again. Any other
//! photo (a RAW, a HEIC, a TIFF, a Snagit capture) is never written to, and no picture is saved for
//! it: PicCraft draws it from its edits. `.PicCraft` holds untouched originals only.
//!
//! The edits themselves, step by step, go in the photo's entry in `.piccraft.json`. The format is
//! described in `STORAGE_DESIGN.md`.

use crate::photo_edit::{Edits, Effect, FixKind, FrameStyle};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

mod picasa;
pub use picasa::{picasa_original, restore, restored};

/// The hidden folder beside the photos.
pub const FOLDER: &str = ".PicCraft";
const VERSION: u32 = 1;
/// The most steps kept for a photo.
pub const MOST_STEPS: usize = 100;

/// Where a photo's untouched original is kept once it has been saved.
pub fn kept_path(photo: &Path) -> PathBuf {
    photo.with_file_name(FOLDER).join(photo.file_name().unwrap_or_default())
}

/// The photo that a file in `.PicCraft` is the untouched original of.
pub fn photo_of_kept(kept: &Path) -> Option<PathBuf> {
    let folder = kept.parent().filter(|dir| dir.file_name().is_some_and(|name| name == FOLDER))?;
    Some(folder.with_file_name(kept.file_name()?))
}

/// Where Betas 12 and 13 kept a finished picture of a photo that isn't written to. None is made any
/// more, and those that are there are left alone.
pub fn finished_path(photo: &Path) -> PathBuf {
    let name = photo.file_name().unwrap_or_default().to_string_lossy();
    photo.with_file_name(FOLDER).join(format!("{name}.edited.jpg"))
}

/// The finished picture from Beta 12 or 13, to show only if the edits themselves are missing or
/// can't be read. It has the file's own modified time, so one made from an earlier version of the
/// file isn't used.
pub fn stand_in(photo: &Path) -> Option<PathBuf> {
    let path = finished_path(photo);
    let made = seconds(&path)?;
    // Some disks count in steps of two seconds.
    if seconds(photo).is_none_or(|own| own.abs_diff(made) > 2) { return None; }
    let steps = crate::tags::edits_on_disk(photo);
    (!steps.is_some_and(|value| Stored::read(&value).is_some())).then_some(path)
}

/// What belongs to a photo in `.PicCraft` and in Picasa's folders, for deleting it together with
/// the photo.
pub fn files_of(photo: &Path) -> Vec<PathBuf> {
    [kept_path(photo), finished_path(photo)].into_iter().filter(|p| p.is_file()).chain(picasa::files_of(photo)).collect()
}

/// Moves a whole photo to its `.PicCraft` folder, out of the library. Returns where it is now.
pub fn put_away(photo: &Path) -> Result<PathBuf, String> {
    hidden_folder(photo)?;
    let to = Some(kept_path(photo)).filter(|to| !to.exists()).unwrap_or_else(|| unused(&kept_path(photo)));
    crate::file_ops::move_file_preserving_timestamps(photo, &to)?;
    Ok(to)
}

/// Takes a moved photo's files in `.PicCraft` and in Picasa's folders along. Returns what could not
/// be taken.
pub fn move_along(old: &Path, new: &Path) -> Vec<(PathBuf, String)> {
    let mut problems = Vec::new();
    for place in [kept_path, finished_path] {
        let (from, to) = (place(old), place(new));
        if !from.is_file() || from == to { continue; }
        let same_file = from.to_string_lossy().to_lowercase() == to.to_string_lossy().to_lowercase();
        let moved = hidden_folder(new)
            // What another photo of that name left behind.
            .and_then(|_| if to.exists() && !same_file { set_aside(&to).map(|_| ()) } else { Ok(()) })
            .and_then(|_| crate::file_ops::move_file_preserving_timestamps(&from, &to));
        if let Err(reason) = moved {
            problems.push((from, format!("The photo moved without its original from before it was edited: {reason}")));
        }
    }
    // Only goes when nothing is left in it.
    let _ = fs::remove_dir(old.with_file_name(FOLDER));
    problems.extend(picasa::move_along(old, new));
    problems
}

/// Whether edits go into the photo's own file.
pub fn saves_in_place(photo: &Path) -> bool {
    writes_to(photo) == Some(true)
}

/// Whether only the edits of this photo are kept, because PicCraft never writes to such a file.
/// Not for a file that can't be read, as it isn't known what that is.
pub fn keeps_only_steps(photo: &Path) -> bool {
    writes_to(photo) == Some(false)
}

fn writes_to(photo: &Path) -> Option<bool> {
    use std::io::Read;
    if crate::scanner::is_raw_extension(photo) || crate::snagit::is_snagx(photo) { return Some(false); }
    let mut start = [0; 8];
    fs::File::open(photo).and_then(|mut f| f.read_exact(&mut start)).ok()?;
    Some(start.starts_with(&[0xFF, 0xD8, 0xFF]) || start == *b"\x89PNG\r\n\x1a\n")
}

fn seconds(path: &Path) -> Option<u64> {
    let time = fs::metadata(path).ok().filter(|m| m.is_file())?.modified().ok()?;
    time.duration_since(std::time::UNIX_EPOCH).ok().map(|d| d.as_secs())
}

/// Makes the photo's `.PicCraft` folder if it isn't there.
fn hidden_folder(photo: &Path) -> Result<PathBuf, String> {
    let folder = photo.with_file_name(FOLDER);
    if !folder.is_dir() {
        fs::create_dir_all(&folder).map_err(|e| format!("Could not make the folder {}: {e}", folder.display()))?;
        crate::platform::hide_folder(&folder);
    }
    Ok(folder)
}

// ---------------------------------------------------------------- the steps

/// Every state the photo went through, and which one it is in.
#[derive(Debug, Clone, PartialEq)]
pub struct History {
    /// The first has nothing done to it.
    pub states: Vec<Edits>,
    pub at: usize,
}

impl Default for History {
    fn default() -> Self {
        Self { states: vec![Edits::default()], at: 0 }
    }
}

impl History {
    pub fn now(&self) -> &Edits {
        &self.states[self.at]
    }

    /// The same for the photo turned clockwise by this many quarter turns.
    pub fn turned(mut self, quarters: u8) -> Self {
        for state in &mut self.states { *state = state.turned(quarters); }
        self
    }

    /// Leaves out the oldest steps when there are too many. The photo before any stays.
    pub fn trim(&mut self) {
        let extra = self.states.len().saturating_sub(MOST_STEPS + 1);
        // The state it is in must stay too.
        let extra = extra.min(self.at.saturating_sub(1));
        self.states.drain(1..1 + extra);
        self.at -= extra;
        self.states.truncate(MOST_STEPS + 1);
    }
}

/// Where a RAW starts from is not an edit.
pub fn does_nothing(edits: &Edits) -> bool {
    Edits { camera_start: None, clipping: None, ..edits.clone() }.is_none()
}

/// Whether two states give the same picture.
pub fn same_picture(a: &Edits, b: &Edits) -> bool {
    a == b || (does_nothing(a) && does_nothing(b))
}

fn to_value(edits: &Edits) -> Value {
    fn tidy(value: &mut Value) {
        if let Value::Object(map) = value {
            map.retain(|_, v| !v.is_null());
            map.values_mut().for_each(tidy);
        }
    }
    // By way of text, or 0.1 would be written as 0.10000000149011612.
    let mut value: Value = serde_json::to_string(edits).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    tidy(&mut value);
    if let Some(Value::Object(tune)) = value.get_mut("tune") { tune.retain(|_, v| v.as_f64() != Some(0.0)); }
    value
}

fn from_value(value: &Value) -> Option<Edits> {
    let mut e: Edits = serde_json::from_value(value.clone()).ok()?;
    let unit = |v: f32| v.clamp(0.0, 1.0);
    for fix in &mut e.fixes { fix.radius = fix.radius.clamp(0.0, 0.5); }
    e.crop = e.crop.map(|c| c.map(unit)).filter(|[l, t, r, b]| r - l > 0.001 && b - t > 0.001);
    e.raw_denoise = unit(e.raw_denoise);
    if let Some(frame) = &mut e.frame { crate::saved_effects::tidy_frame(frame); }
    Some(e)
}

/// What to change in `a` to get `b`. A `null` takes a setting away.
fn difference(a: &Map<String, Value>, b: &Map<String, Value>) -> Map<String, Value> {
    let mut out = Map::new();
    for (key, new) in b {
        match (a.get(key), new) {
            (Some(old), new) if old == new => {}
            (Some(Value::Object(old)), Value::Object(new)) => { out.insert(key.clone(), Value::Object(difference(old, new))); }
            _ => { out.insert(key.clone(), new.clone()); }
        }
    }
    for key in a.keys().filter(|k| !b.contains_key(*k)) { out.insert(key.clone(), Value::Null); }
    out
}

fn change(value: &mut Map<String, Value>, by: &Map<String, Value>) {
    for (key, new) in by {
        match (value.get_mut(key), new) {
            (_, Value::Null) => { value.remove(key); }
            (Some(Value::Object(old)), Value::Object(new)) => change(old, new),
            _ => { value.insert(key.clone(), new.clone()); }
        }
    }
}

/// Effects are stored by name, so a later version can add or reorder them.
pub mod by_name {
    use super::*;
    use crate::photo_edit::Values;
    use std::collections::BTreeMap;
    type Stored = BTreeMap<String, BTreeMap<String, f32>>;

    pub fn serialize<S: serde::Serializer>(effects: &[Option<Values>; Effect::ALL.len()], s: S) -> Result<S::Ok, S::Error> {
        let stored: Stored = Effect::ALL.iter().zip(effects).filter_map(|(effect, values)| {
            let sliders = effect.controls().iter().zip(values.as_ref()?).map(|(c, v)| (c.label.to_string(), *v)).collect();
            Some((effect.label().to_string(), sliders))
        }).collect();
        stored.serialize(s)
    }

    pub fn deserialize<'de, D: serde::Deserializer<'de>>(d: D) -> Result<[Option<Values>; Effect::ALL.len()], D::Error> {
        let stored = Stored::deserialize(d)?;
        Ok(Effect::ALL.map(|effect| stored.get(effect.label()).map(|sliders| {
            let mut values = effect.start();
            for (v, control) in values.iter_mut().zip(effect.controls()) {
                if let Some(saved) = sliders.get(control.label) { *v = saved.clamp(control.least, 1.0); }
            }
            values
        })))
    }
}

/// What changed from one step to the next, in a few words.
pub fn step_name(a: &Edits, b: &Edits) -> String {
    if does_nothing(b) && !does_nothing(a) { return "Reset All".into(); }
    let parts = changes(a, b);
    match parts.len() {
        0 => "Change".into(),
        1 | 2 => parts.join(", "),
        n => format!("{}, {} and {} more", parts[0], parts[1], n - 2),
    }
}

/// Everything that differs between two states, each in a few words.
pub fn changes(a: &Edits, b: &Edits) -> Vec<String> {
    let mut parts: Vec<String> = Vec::new();
    if b.camera_start != a.camera_start {
        parts.push(match b.camera_start { Some(true) => "Start from Camera Look", Some(false) => "Start from Plain RAW", None => "Usual RAW start" }.into());
    }
    if b.fixes != a.fixes {
        parts.push(match b.fixes.last().filter(|_| b.fixes.len() > a.fixes.len()).map(|f| f.kind) {
            Some(FixKind::RedEye) => "Red-Eye", Some(FixKind::Retouch) => "Retouch", None => "Fix removed",
        }.into());
    }
    if b.lines != a.lines { parts.push(if b.lines.is_empty() { "Straightening removed" } else { "Straighten by lines" }.into()); }
    else if b.straighten != a.straighten { parts.push(format!("Straighten {:+.1}\u{b0}", b.straighten)); }
    if b.crop != a.crop { parts.push(if b.crop.is_some() { "Crop" } else { "Crop removed" }.into()); }
    for (was, now, name) in [(a.auto_contrast, b.auto_contrast, "Auto Contrast"), (a.auto_color, b.auto_color, "Auto Color")] {
        if was != now { parts.push(if now { name.into() } else { format!("{name} off") }); }
    }
    let (s, t) = (&a.tune, &b.tune);
    let sliders = [
        (s.contrast, t.contrast, "Contrast"), (s.highlights, t.highlights, "Highlights"), (s.shadows, t.shadows, "Shadows"),
        (s.whites, t.whites, "Whites"), (s.blacks, t.blacks, "Blacks"), (s.temperature, t.temperature, "Temperature"),
        (s.tint, t.tint, "Tint"), (s.vibrance, t.vibrance, "Vibrance"), (s.saturation, t.saturation, "Saturation"),
        (s.texture, t.texture, "Texture"), (s.clarity, t.clarity, "Clarity"), (s.dehaze, t.dehaze, "Dehaze"),
        (s.noise, t.noise, "Noise"), (s.color_noise, t.color_noise, "Color Noise"), (a.raw_denoise, b.raw_denoise, "Denoise RAW"),
    ];
    if s.exposure != t.exposure { parts.push(format!("Exposure {:+.2}", t.exposure)); }
    parts.extend(sliders.iter().filter(|(was, now, _)| was != now).map(|(_, now, name)| format!("{name} {:+.0}", now * 100.0)));
    let sharpen = [a, b].map(|e| e.effects[Effect::Sharpen.index()].unwrap_or_else(|| { let mut off = Effect::Sharpen.start(); off[0] = 0.0; off }));
    for (i, name) in ["Sharpen", "Sharpen Radius", "Sharpen Threshold"].into_iter().enumerate() {
        // The other two don't matter while it is off.
        if sharpen[0][i] != sharpen[1][i] && (i == 0 || sharpen[1][0] > 0.0) { parts.push(format!("{name} {:+.0}", sharpen[1][i] * 100.0)); }
    }
    for (effect, (was, now)) in Effect::ALL.iter().zip(a.effects.iter().zip(&b.effects)).filter(|(e, _)| e.is_listed()) {
        match (was, now) {
            (Some(_), None) => parts.push(format!("{} removed", effect.label())),
            (None, Some(_)) => parts.push(effect.label().into()),
            (was, now) if was != now => parts.push(format!("{} changed", effect.label())),
            _ => {}
        }
    }
    if a.focus != b.focus && parts.is_empty() { parts.push("Sharp spot moved".into()); }
    match (&a.frame, &b.frame) {
        (Some(_), None) => parts.push("Frame removed".into()),
        (was, Some(now)) if was.as_ref() != Some(now) => {
            let new = was.as_ref().is_none_or(|w| w.style != now.style);
            let name = match now.style { FrameStyle::Border => "Border", FrameStyle::Mat => "Mat", FrameStyle::Instant => "Instant frame", FrameStyle::Showcase => "Showcase frame" };
            parts.push(if new { name.into() } else { format!("{name} changed") });
        }
        _ => {}
    }
    parts
}

/// The edits in a photo's entry in `.piccraft.json`, for the way it is shown now. `None` if there
/// are none, or a newer PicCraft wrote them.
pub fn saved_now(value: Option<&Value>, shown: u8) -> Option<Edits> {
    let (stored, history) = Stored::read(value?)?;
    Some(history.now().turned((shown % 4 + 4 - stored.shown % 4) % 4))
}

/// The edits with this photo's camera settings written out on its frame, if they belong there.
pub fn with_camera_line(mut edits: Edits, photo: &Path) -> Edits {
    if let Some(frame) = edits.frame.as_mut().filter(|f| f.camera_line) {
        frame.camera_line = false;
        if frame.style == FrameStyle::Showcase {
            let own = std::mem::take(&mut frame.caption.lines[0]);
            let camera = crate::photo_details::read_camera_line(photo);
            frame.caption.lines = match camera { Some(camera) => [camera, own], None => [own, String::new()] };
        }
    }
    edits
}

// ---------------------------------------------------------------- what is stored

/// A file as PicCraft left it, to tell whether another program changed it since.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Written {
    size: u64,
    modified: u64,
    hash: String,
}

impl Written {
    fn of(path: &Path) -> Option<Self> {
        let bytes = fs::read(path).ok()?;
        Some(Self { size: bytes.len() as u64, modified: seconds(path)?, hash: hash(&bytes) })
    }

    pub fn is(&self, path: &Path) -> bool {
        let Ok(meta) = fs::metadata(path) else { return false };
        meta.len() == self.size && (seconds(path) == Some(self.modified) || fs::read(path).is_ok_and(|b| hash(&b) == self.hash))
    }
}

fn hash(bytes: &[u8]) -> String {
    format!("{:016x}", crate::disk_cache::fnv1a_64(bytes, 0xcbf29ce484222325))
}

/// The edited JPEG that Betas 12 and 13 could save beside a RAW. It is only noted, never written.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EditedCopy {
    name: String,
    file: Written,
}

/// A photo's `edits` in `.piccraft.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Stored {
    version: u32,
    /// The edits are in the photo's own file, and `.PicCraft` has the original.
    in_place: bool,
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    start: Map<String, Value>,
    /// Each is what changed from the one before.
    steps: Vec<Map<String, Value>>,
    /// How many of the steps are in the saved picture.
    at: usize,
    /// Quarter turns clockwise from the original to the way it was shown when it was saved.
    turned: u8,
    /// Quarter turns PicCraft and Picasa gave the photo's file right after it was saved.
    shown: u8,
    file: Written,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    copy: Option<EditedCopy>,
    /// The words on its frame, camera settings included, for a picture that is drawn again later.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    words: Option<[String; 2]>,
}

impl Stored {
    fn read(value: &Value) -> Option<(Self, History)> {
        if value.get("version")?.as_u64()? != u64::from(VERSION) { return None; }
        let stored: Stored = serde_json::from_value(value.clone()).ok()?;
        let mut now = stored.start.clone();
        let mut states = vec![from_value(&Value::Object(now.clone()))?];
        for step in &stored.steps {
            change(&mut now, step);
            states.push(from_value(&Value::Object(now.clone()))?);
        }
        let at = stored.at.min(states.len() - 1);
        Some((stored, History { states, at }))
    }
}

/// What is known about a saved photo, kept while it is open.
#[derive(Debug, Clone, Default)]
pub struct Record {
    /// The photo's file as it was saved. `None` if it never was.
    pub file: Option<Written>,
    copy: Option<EditedCopy>,
}

impl Record {
    /// For a picture of the panel: as if the photo had been saved.
    pub fn for_demo() -> Self {
        Self { file: Some(Written { size: 0, modified: 0, hash: String::new() }), copy: None }
    }
}

/// How to open a photo for editing.
#[derive(Debug, Clone)]
pub struct Opening {
    /// The file to start from.
    pub original: PathBuf,
    /// Quarter turns clockwise from that file to the way the photo is shown.
    pub turn: u8,
    pub history: History,
    pub record: Record,
}

/// What was found for a photo.
pub struct Found {
    pub open: Opening,
    /// Another program changed the photo after PicCraft saved it, or PicCraft's own notes on it are
    /// gone. This is what was there before.
    pub earlier: Option<Opening>,
    /// A newer PicCraft wrote the edits, or they are damaged. They must not be written over.
    pub unreadable: bool,
}

/// Finds a photo's original and its saved edits. `shown` is how far PicCraft and Picasa turn its
/// file now.
pub fn find(photo: &Path, value: Option<&Value>, shown: u8) -> Found {
    let fresh = || Opening { original: photo.to_path_buf(), turn: shown % 4, history: History::default(), record: Record::default() };
    let kept = kept_path(photo);
    let mut found = Found { open: fresh(), earlier: None, unreadable: false };
    let Some(value) = value else {
        if kept.is_file() && saves_in_place(photo) && !same_bytes(&kept, photo) {
            found.earlier = Some(Opening { original: kept, ..fresh() });
        }
        return found;
    };
    let Some((stored, history)) = Stored::read(value) else {
        found.unreadable = true;
        return found;
    };
    let since = (shown % 4 + 4 - stored.shown % 4) % 4;
    let mut open = Opening {
        original: if stored.in_place { kept } else { photo.to_path_buf() },
        turn: (stored.turned + since) % 4,
        history: history.turned(since),
        record: Record { file: Some(stored.file.clone()), copy: stored.copy },
    };
    if !stored.in_place {
        found.open = open;
    } else if !open.original.is_file() {
        // Nothing to go back to: what is there now is all there is.
    } else if stored.file.is(photo) {
        found.open = open;
    } else {
        open.record.file = None;
        found.earlier = Some(open);
    }
    found
}

// ---------------------------------------------------------------- virtual versions

const NEWER: &str = "This version was edited in a newer PicCraft, which this one can't read";

/// What a photo's versions are drawn on: the photo as it was before any edits were saved in it.
fn version_original(photo: &Path) -> PathBuf {
    Some(kept_path(photo)).filter(|kept| kept.is_file()).unwrap_or_else(|| photo.to_path_buf())
}

/// `find` for a version of the photo.
pub fn find_version(photo: &Path, value: Option<&Value>, shown: u8) -> Found {
    let mut open = Opening { original: version_original(photo), turn: shown % 4, history: History::default(), record: Record::default() };
    let read = value.map(Stored::read);
    if let Some(Some((stored, history))) = &read {
        let since = (shown % 4 + 4 - stored.shown % 4) % 4;
        (open.turn, open.history) = ((stored.turned + since) % 4, history.clone().turned(since));
        open.record.file = Some(stored.file.clone());
    }
    Found { open, earlier: None, unreadable: matches!(read, Some(None)) }
}

/// How to draw a version, or a photo that isn't written to.
#[derive(Debug, Clone)]
pub struct Look {
    pub original: PathBuf,
    /// Quarter turns clockwise for the original, before the edits.
    pub turn: u8,
    pub edits: Edits,
    /// And for the finished picture.
    pub after: u8,
}

/// Reads how a version looks from its saved edits. `shown` is how far PicCraft and Picasa turn it.
pub fn version_look(photo: &Path, value: Option<&Value>, shown: u8) -> Result<Look, String> {
    let value = value.ok_or("The edits of this version are missing")?;
    look(photo, version_original(photo), value, shown).ok_or_else(|| NEWER.into())
}

/// How a photo that isn't written to looks with the edits saved for it. `None` if it has none, or
/// they can't be read.
pub fn own_look(photo: &Path, shown: u8) -> Option<Look> {
    let value = crate::tags::edits_on_disk(photo)?;
    look(photo, photo.to_path_buf(), &value, shown).filter(|look| !does_nothing(&look.edits))
}

fn look(photo: &Path, original: PathBuf, value: &Value, shown: u8) -> Option<Look> {
    let (stored, history) = Stored::read(value)?;
    let mut edits = history.now().clone();
    if let Some(frame) = edits.frame.as_mut().filter(|f| f.camera_line) {
        frame.camera_line = false;
        frame.caption.lines = stored.words.unwrap_or_else(|| {
            // It was written by an earlier PicCraft, which didn't write the settings down.
            let own = std::mem::take(&mut frame.caption.lines[0]);
            let camera = crate::photo_details::read_camera_line(photo);
            match camera { Some(camera) => [camera, own], None => [own, String::new()] }
        });
    }
    Some(Look { original, turn: stored.turned, edits, after: (shown % 4 + 4 - stored.shown % 4) % 4 })
}

/// The edits a new version of a photo starts with: the photo's own, as they were saved.
pub fn new_version(photo: &Path, value: Option<&Value>, shown: u8) -> Result<Value, String> {
    let found = find(photo, value, shown);
    if found.unreadable { return Err("The photo was edited in a newer PicCraft, which this one can't read".into()); }
    if found.earlier.is_some() { return Err("Another program changed the photo after it was edited here. Open it in the Edit panel and save it first".into()); }
    version_value(photo, found.open.turn, shown, found.open.history, None)
}

pub fn version_value(photo: &Path, turned: u8, shown: u8, mut history: History, words: Option<[String; 2]>) -> Result<Value, String> {
    history.trim();
    let meta = fs::metadata(photo).map_err(|e| format!("The photo could not be read: {e}"))?;
    // Nothing is written to the file, so there is no need to read all of it.
    let file = Written { size: meta.len(), modified: seconds(photo).unwrap_or_default(), hash: String::new() };
    let (start, steps) = written_down(&history);
    let stored = Stored { version: VERSION, in_place: false, start, steps, at: history.at, turned: turned % 4, shown: shown % 4, file, copy: None, words };
    serde_json::to_value(&stored).map_err(|e| format!("The edits could not be written down: {e}"))
}

/// The first state, and what changed in each step after it.
fn written_down(history: &History) -> (Map<String, Value>, Vec<Map<String, Value>>) {
    let map = |edits: &Edits| match to_value(edits) { Value::Object(map) => map, _ => Map::new() };
    let maps: Vec<Map<String, Value>> = history.states.iter().map(map).collect();
    let steps = maps.windows(2).map(|w| difference(&w[0], &w[1])).collect();
    (maps.into_iter().next().unwrap_or_default(), steps)
}

/// Writes down the edits of a version, or of a photo that isn't written to. Only the entry in
/// `.piccraft.json` changes, never a picture.
pub fn write_steps(job: &SaveJob) -> Result<Saved, Problem> {
    let shown = (job.picasa + job.rotation) % 4;
    let words = job.edits.frame.as_ref().map(|f| f.caption.lines.clone()).filter(|_| job.history.now().frame.as_ref().is_some_and(|f| f.camera_line));
    let mut history = job.history.clone();
    for state in &mut history.states { pin_start(state, &job.photo, &job.camera_previews); }
    let mut value = version_value(&job.photo, job.turn, shown, history, words)?;
    if let (Some(copy), false) = (&job.record.copy, job.version) {
        value["copy"] = serde_json::to_value(copy).map_err(|e| format!("The edits could not be written down: {e}"))?;
    }
    let find = if job.version { find_version } else { find };
    let open = find(&job.photo, Some(&value), shown).open;
    Ok(Saved { value, rotation: job.rotation % 4, open, in_place: false })
}

/// The edits of a RAW for the DNG made from it. They go on from the sensor data, which only the DNG
/// lets PicCraft read.
pub fn for_dng(mut value: Value) -> Value {
    if value["start"].is_object() { value["start"]["camera_start"] = Value::Bool(false); }
    for step in value["steps"].as_array_mut().into_iter().flatten().filter_map(Value::as_object_mut) { step.remove("camera_start"); }
    value
}

/// Writes down what a RAW started from, so that it doesn't change when RAW Settings does.
pub fn pin_start(edits: &mut Edits, photo: &Path, previews: &crate::raw_settings::CameraPreviews) {
    if crate::scanner::is_raw_extension(photo) { edits.camera_start.get_or_insert(previews.enabled(photo)); }
}

fn same_bytes(a: &Path, b: &Path) -> bool {
    let size = |p| fs::metadata(p).map(|m| m.len()).ok();
    size(a) == size(b) && matches!((fs::read(a), fs::read(b)), (Ok(a), Ok(b)) if a == b)
}

// ---------------------------------------------------------------- saving

pub struct SaveJob {
    pub photo: PathBuf,
    /// The photo's size and time when it was opened. `None` replaces it whatever it is now.
    pub seen: Option<crate::file_meta::Stamp>,
    pub original: PathBuf,
    pub turn: u8,
    pub history: History,
    /// The last of them, with every word on its frame written out.
    pub edits: Edits,
    pub record: Record,
    /// Quarter turns from Picasa and from PicCraft.
    pub picasa: u8,
    pub rotation: u8,
    pub camera_previews: crate::raw_settings::CameraPreviews,
    /// This is a virtual version, so no picture is written at all.
    pub version: bool,
}

pub struct Saved {
    /// For the photo's entry in `.piccraft.json`.
    pub value: Value,
    /// How far PicCraft turns the file from now on.
    pub rotation: u8,
    pub open: Opening,
    pub in_place: bool,
}

#[derive(Debug, PartialEq)]
pub enum Problem {
    /// Another program changed the photo while it was open.
    Changed,
    Failed(String),
}

impl From<String> for Problem {
    fn from(reason: String) -> Self {
        Problem::Failed(reason)
    }
}

/// Saves a photo's edits. Whatever goes wrong, the photo is either as it was or saved whole.
pub fn save(job: SaveJob) -> Result<Saved, Problem> {
    if job.version { return write_steps(&job); }
    match writes_to(&job.original) {
        Some(true) => {}
        Some(false) => return write_steps(&job),
        // A JPEG that can't be read for a moment must not be taken for a file that is never written to.
        None => return Err("The photo could not be read".to_string().into()),
    }
    let result = write(&job);
    if result.is_err() {
        // Only goes when nothing is in it.
        let _ = fs::remove_dir(job.photo.with_file_name(FOLDER));
    }
    result
}

fn write(job: &SaveJob) -> Result<Saved, Problem> {
    let photo = job.photo.as_path();
    let unchanged = || match &job.seen {
        Some(seen) if crate::file_meta::Stamp::of(photo).as_ref() != Some(seen) => Err(Problem::Changed),
        _ => Ok(()),
    };
    unchanged()?;
    let folder = hidden_folder(photo)?;
    let nothing = does_nothing(&job.edits);
    let mut history = job.history.clone();
    history.trim();

    // Made first, so that nothing has been touched if it can't be.
    let picture = if nothing { fs::read(&job.original).map_err(|e| format!("Could not read the original: {e}"))? }
        else { crate::export::edited_file(&job.original, job.turn, &job.edits, &job.camera_previews, job.picasa)? };
    unchanged()?;
    let kept = kept_path(photo);
    if job.original != kept {
        keep(photo, &kept)?;
    } else if job.record.file.as_ref().is_none_or(|f| !f.is(photo)) && !same_bytes(photo, &kept) {
        // What another program made of it is kept as well.
        keep(photo, &unused(&kept))?;
    }
    unchanged()?;
    replace(photo, &folder, &picture)?;
    // The turn is in the picture now, or for the original it is what brought it upright.
    let rotation = if nothing { (job.turn + 4 - job.picasa % 4) % 4 } else { 0 };
    let file = Written::of(photo).ok_or_else(|| "The saved photo could not be read again".to_string())?;
    let record = Record { file: Some(file.clone()), copy: job.record.copy.clone() };
    let (start, steps) = written_down(&history);
    let stored = Stored {
        version: VERSION,
        in_place: true,
        steps,
        start,
        at: history.at,
        turned: job.turn % 4,
        shown: (job.picasa + rotation) % 4,
        file,
        copy: record.copy.clone(),
        words: None,
    };
    let value = serde_json::to_value(&stored).map_err(|e| format!("The edits could not be written down: {e}"))?;
    Ok(Saved { value, rotation, open: Opening { original: kept, turn: job.turn % 4, history, record }, in_place: true })
}

/// Puts a checked copy of a file at `to`. Something else that is there is set aside.
fn keep(from: &Path, to: &Path) -> Result<(), String> {
    if to.exists() {
        if same_bytes(from, to) { return Ok(()); }
        set_aside(to)?;
    }
    let bytes = fs::read(from).map_err(|e| format!("Could not read the photo: {e}"))?;
    let result = write_checked(to, &bytes);
    if result.is_err() { let _ = fs::remove_file(to); }
    result.map_err(|e| format!("The original could not be kept, so nothing was saved: {e}"))?;
    if let (Ok(time), Ok(file)) = (fs::metadata(from).and_then(|m| m.modified()), fs::File::options().write(true).open(to)) {
        let _ = file.set_modified(time);
    }
    Ok(())
}

fn write_checked(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut file = fs::File::create(path)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    if fs::read(path)? != bytes { return Err(std::io::Error::other("the copy came out different")); }
    Ok(())
}

/// Puts `bytes` in place of a file in one step, so it is never half written.
fn replace(path: &Path, folder: &Path, bytes: &[u8]) -> Result<(), String> {
    let part = folder.join(format!("{}.tmp", path.file_name().unwrap_or_default().to_string_lossy()));
    write_checked(&part, bytes).and_then(|_| fs::rename(&part, path)).map_err(|e| {
        let _ = fs::remove_file(&part);
        format!("Could not save {}: {e}", path.file_name().unwrap_or_default().to_string_lossy())
    })
}

/// A free name beside `path`, for an earlier version.
fn unused(path: &Path) -> PathBuf {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let ext = path.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    (1..).map(|n| path.with_file_name(format!("{stem} (earlier {n}){ext}"))).find(|p| !p.exists()).unwrap_or_default()
}

fn set_aside(path: &Path) -> Result<PathBuf, String> {
    let to = unused(path);
    fs::rename(path, &to).map_err(|e| format!("Could not set aside {}: {e}", path.display()))?;
    Ok(to)
}

#[cfg(test)]
mod tests;
