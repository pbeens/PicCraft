//! Effects saved under a name, to use on other photos.
//!
//! They are kept in one versioned, portable JSON file (`effects.json`) beside the app config.
//! Effects and their sliders are stored by name, so a later version can add or reorder them.

use crate::photo_edit::{Edits, Effect, Frame, Tuning, WARM};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

const VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedEffect {
    pub name: String,
    #[serde(default)]
    pub effects: BTreeMap<String, BTreeMap<String, f32>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tuning: Option<Tuning>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame: Option<Frame>,
}

impl SavedEffect {
    /// Leaves out what belongs to one photo: its crop and fixes, the sharp spot, and the words on
    /// its frame. Sharpen is one of the sliders.
    pub fn of(name: &str, edits: &Edits, tuning: bool, frame: bool) -> Self {
        let effects = Effect::ALL.iter().zip(&edits.effects).filter(|(e, _)| tuning || e.is_listed()).filter_map(|(effect, values)| {
            let sliders = effect.controls().iter().zip(values.as_ref()?).map(|(c, v)| (c.label.to_string(), *v)).collect();
            Some((effect.label().to_string(), sliders))
        }).collect();
        let mut frame = edits.frame.clone().filter(|_| frame);
        if let Some(frame) = &mut frame { frame.caption.lines = Default::default(); }
        Self { name: name.trim().to_string(), effects, tuning: tuning.then_some(edits.tune), frame }
    }

    /// Takes the place of the effects in use. The sliders and the frame stay unless they were saved too.
    pub fn apply(&self, edits: &mut Edits) {
        for (effect, values) in Effect::ALL.iter().zip(&mut edits.effects) {
            // Sharpen stays like the other sliders, unless it was saved. Older ones have it without them.
            if !effect.is_listed() && self.tuning.is_none() && !self.effects.contains_key(effect.label()) { continue; }
            *values = self.effects.get(effect.label()).map(|saved| {
                let mut values = effect.start();
                for (v, control) in values.iter_mut().zip(effect.controls()) {
                    if let Some(saved) = saved.get(control.label) { *v = saved.clamp(control.least, 1.0); }
                }
                values
            });
        }
        if !Effect::ALL.iter().any(|e| e.has_spot() && edits.effects[e.index()].is_some()) { edits.focus = None; }
        if let Some(t) = self.tuning { edits.tune = t; }
        // Warm is now a setting of the Color sliders.
        if let Some([warmth, tint, ..]) = edits.effects[Effect::Warm.index()].take() {
            let (old_warm, old_tint) = self.tuning.map_or((0.0, 0.0), |t| (t.temperature, t.tint));
            edits.tune.temperature = (old_warm + 2.0 * WARM * warmth).clamp(-1.0, 1.0);
            edits.tune.tint = (old_tint + 0.5 * tint).clamp(-1.0, 1.0);
        }
        if let Some(saved) = &self.frame { use_frame(saved, edits); }
    }

    /// What it holds, in words.
    pub fn contents(&self) -> String {
        let mut parts: Vec<&str> = Effect::ALL.iter().filter(|e| e.is_listed() || self.tuning.is_none()).map(|e| e.label()).filter(|l| self.effects.contains_key(*l)).collect();
        if self.tuning.is_some() { parts.push("Sliders"); }
        if self.frame.is_some() { parts.push("Frame"); }
        parts.join(", ")
    }
}

/// Puts this frame on, and keeps the words already on the photo's own frame.
pub fn use_frame(saved: &Frame, edits: &mut Edits) {
    let words = edits.frame.take().map(|f| f.caption.lines).unwrap_or_default();
    let mut frame = saved.clone();
    tidy_frame(&mut frame);
    frame.caption.lines = words;
    edits.frame = Some(frame);
}

/// Brings every setting of a stored frame within its limits.
pub fn tidy_frame(frame: &mut Frame) {
    frame.width = frame.width.clamp(0.0, 1.0);
    frame.outer_width = frame.outer_width.clamp(0.0, 1.0);
    frame.caption.size = frame.caption.size.clamp(0.0, 1.0);
    frame.glow = frame.glow.clamp(0.0, 1.0);
    // Sides that no print has would make a picture too large to hold.
    frame.size = frame.size.filter(|[a, b]| *a > 0.0 && *b > 0.0 && a.max(*b) / a.min(*b) <= 4.0);
}

/// A frame saved on its own.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedFrame {
    pub name: String,
    pub frame: Frame,
}

#[derive(Serialize, Deserialize)]
struct EffectsFile {
    version: u32,
    #[serde(default)]
    effects: Vec<SavedEffect>,
    #[serde(default)]
    frames: Vec<SavedFrame>,
}

pub struct SavedEffects {
    list: Vec<SavedEffect>,
    frames: Vec<SavedFrame>,
    path: Option<PathBuf>,
    /// The file is there but can't be read, so it must not be written over.
    unreadable: bool,
}

impl SavedEffects {
    pub fn default_path() -> Option<PathBuf> {
        crate::albums::AlbumStore::default_path().map(|p| p.with_file_name("effects.json"))
    }

    /// Without a path they are only kept in memory.
    pub fn load_from(path: Option<PathBuf>) -> Self {
        let mut unreadable = false;
        let (mut list, mut frames) = (Vec::new(), Vec::new());
        if let Some(path) = path.as_deref().filter(|p| p.exists()) {
            match std::fs::read_to_string(path).ok().and_then(|raw| serde_json::from_str::<EffectsFile>(&raw).ok()) {
                Some(file) if file.version <= VERSION => (list, frames) = (file.effects, file.frames),
                _ => unreadable = true,
            }
        }
        Self { list, frames, path, unreadable }
    }

    pub fn list(&self) -> &[SavedEffect] {
        &self.list
    }

    pub fn has(&self, name: &str) -> bool {
        self.list.iter().any(|s| s.name.eq_ignore_ascii_case(name.trim()))
    }

    /// Adds it, or puts it in the place of the one with the same name.
    pub fn save(&mut self, new: SavedEffect) -> Result<(), String> {
        let mut list = self.list.clone();
        match list.iter_mut().find(|s| s.name.eq_ignore_ascii_case(&new.name)) {
            Some(old) => *old = new,
            None => list.push(new),
        }
        list.sort_by_key(|s| s.name.to_lowercase());
        self.write(list, self.frames.clone())
    }

    pub fn delete(&mut self, name: &str) -> Result<(), String> {
        self.write(self.list.iter().filter(|s| s.name != name).cloned().collect(), self.frames.clone())
    }

    pub fn frames(&self) -> &[SavedFrame] {
        &self.frames
    }

    pub fn has_frame(&self, name: &str) -> bool {
        self.frames.iter().any(|s| s.name.eq_ignore_ascii_case(name.trim()))
    }

    /// The same as `save`, for a frame. Its words stay with the photo.
    pub fn save_frame(&mut self, name: &str, frame: &Frame) -> Result<(), String> {
        let mut new = SavedFrame { name: name.trim().to_string(), frame: frame.clone() };
        new.frame.caption.lines = Default::default();
        let mut frames = self.frames.clone();
        match frames.iter_mut().find(|s| s.name.eq_ignore_ascii_case(&new.name)) {
            Some(old) => *old = new,
            None => frames.push(new),
        }
        frames.sort_by_key(|s| s.name.to_lowercase());
        self.write(self.list.clone(), frames)
    }

    pub fn delete_frame(&mut self, name: &str) -> Result<(), String> {
        self.write(self.list.clone(), self.frames.iter().filter(|s| s.name != name).cloned().collect())
    }

    fn write(&mut self, list: Vec<SavedEffect>, frames: Vec<SavedFrame>) -> Result<(), String> {
        if let Some(path) = &self.path {
            if self.unreadable {
                return Err(format!("PicCraft can't read {}, so it was left as it is", path.display()));
            }
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir).map_err(|e| format!("Could not create {}: {e}", dir.display()))?;
            }
            let file = EffectsFile { version: VERSION, effects: list.clone(), frames: frames.clone() };
            let json = serde_json::to_string_pretty(&file).map_err(|e| e.to_string())?;
            craft_atomic::atomic_write(path, json.as_bytes()).map_err(|e| format!("Could not save the effects: {e}"))?;
        }
        (self.list, self.frames) = (list, frames);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::photo_edit::{Caption, FrameStyle};

    fn edits() -> Edits {
        let mut e = Edits { crop: Some([0.1, 0.1, 0.9, 0.9]), focus: Some([0.2, 0.3]), ..Default::default() };
        e.effects[Effect::SoftFocus.index()] = Some([0.5, 0.25, 0.75, 0.0, 0.0]);
        e.tune.contrast = 0.5;
        let caption = Caption { lines: ["Paris".into(), "2026".into()], font: "Georgia".into(), size: 0.5, color: [1, 2, 3] };
        e.frame = Some(Frame { style: FrameStyle::Instant, width: 0.5, color: [9; 3], caption, ..Default::default() });
        e
    }

    #[test]
    fn an_older_saved_warm_moves_the_color_sliders() {
        let mut old = Edits::default();
        old.effects[Effect::Warm.index()] = Some([0.5, 0.4, 0.0, 0.0, 0.0]);
        let saved = SavedEffect::of("Golden", &old, false, false);
        let mut e = Edits::default();
        // Using it twice is the same as once.
        for _ in 0..2 { saved.apply(&mut e); }
        assert!((e.tune.temperature - WARM).abs() < 1e-5 && (e.tune.tint - 0.2).abs() < 1e-5, "{:?}", e.tune);
        assert!(e.effects.iter().all(|v| v.is_none()));
    }

    #[test]
    fn saved_effects_survive_a_restart_and_leave_each_photos_own_edits() {
        let dir = std::env::temp_dir().join(format!("piccraft_effects_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("effects.json");
        let mut store = SavedEffects::load_from(Some(path.clone()));
        store.save(SavedEffect::of(" Dreamy ", &edits(), true, true)).unwrap();
        store.save(SavedEffect::of("Bare", &edits(), false, false)).unwrap();
        let raw = std::fs::read_to_string(&path).unwrap();
        assert!(raw.contains("\"version\": 1") && raw.contains("Sharp Area") && !raw.contains("Paris"), "{raw}");

        let mut store = SavedEffects::load_from(Some(path));
        assert_eq!(store.list().iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Bare", "Dreamy"]);
        assert_eq!(store.list()[1].contents(), "Soft Focus, Sliders, Frame");
        // Another photo gets the look, and keeps its own crop and words.
        let mut other = Edits { crop: Some([0.0, 0.0, 0.5, 0.5]), ..Default::default() };
        other.effects[0] = Some([1.0; 5]);
        store.list()[1].apply(&mut other);
        assert_eq!((other.effects, other.tune), (edits().effects, edits().tune));
        assert_eq!((other.crop, other.focus), (Some([0.0, 0.0, 0.5, 0.5]), None));
        assert!(other.frame.is_some_and(|f| f.caption.font == "Georgia" && f.caption.lines[0].is_empty()));
        // Without them, tuning and the frame are left alone.
        let mut other = edits();
        other.tune.contrast = -0.3;
        store.list()[0].apply(&mut other);
        assert!(other.tune.contrast == -0.3 && other.frame == edits().frame);

        // The same name replaces, whatever its capitals.
        assert!(store.has("dreamy "));
        store.save(SavedEffect::of("DREAMY", &edits(), false, false)).unwrap();
        assert_eq!(store.list().len(), 2);
        // A frame saved by itself leaves the effects alone, and takes no words along.
        store.save_frame(" Polaroid ", &edits().frame.unwrap()).unwrap();
        store.delete("Bare").unwrap();
        assert_eq!(store.list().len(), 1);
        let mut store = SavedEffects::load_from(store.path.clone());
        assert!(store.has_frame("polaroid") && store.list().len() == 1);
        let mut other = Edits::default();
        other.effects[0] = Some([1.0; 5]);
        use_frame(&store.frames()[0].frame, &mut other);
        assert!(other.effects[0].is_some() && other.frame.is_some_and(|f| f.style == FrameStyle::Instant && f.caption.lines[0].is_empty()));
        store.delete_frame("Polaroid").unwrap();
        assert!(store.frames().is_empty() && store.list().len() == 1);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn sharpen_is_saved_with_the_sliders_and_older_ones_still_have_it() {
        let sharpen = Effect::Sharpen.index();
        let mut sharp = edits();
        sharp.effects[sharpen] = Some([0.7, 0.3, 0.2, 0.0, 0.0]);
        let used = |saved: &SavedEffect, on: &Edits| { let mut e = on.clone(); saved.apply(&mut e); e.effects[sharpen] };
        let (with, without) = (SavedEffect::of("With", &sharp, true, false), SavedEffect::of("Without", &sharp, false, false));
        assert_eq!((used(&with, &edits()), with.contents()), (sharp.effects[sharpen], "Soft Focus, Sliders".into()));
        assert_eq!((used(&without, &edits()), used(&without, &sharp)), (None, sharp.effects[sharpen]));
        // Before Sharpen moved to Detail, it was saved without the sliders too.
        let old: SavedEffect = serde_json::from_str(r#"{"name":"Old","effects":{"Sharpen":{"Amount":0.7,"Radius":0.3,"Threshold":0.2}}}"#).unwrap();
        assert_eq!((used(&old, &Edits::default()), old.contents()), (sharp.effects[sharpen], "Sharpen".into()));
    }

    #[test]
    fn a_file_that_cannot_be_read_is_never_written_over() {
        let dir = std::env::temp_dir().join(format!("piccraft_effects_bad_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("effects.json");
        for text in ["not json", "{\"version\": 99, \"effects\": []}"] {
            std::fs::write(&path, text).unwrap();
            let mut store = SavedEffects::load_from(Some(path.clone()));
            assert!(store.save(SavedEffect::of("New", &edits(), true, true)).is_err());
            assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
            assert!(store.list().is_empty());
        }
        // Settings out of range, or from a later version, do no harm.
        std::fs::write(&path, r#"{"version":1,"effects":[{"name":"Odd","effects":{"Sepia":{"Strength":40,"New":1},"Later":{}}}]}"#).unwrap();
        let store = SavedEffects::load_from(Some(path.clone()));
        let mut e = Edits::default();
        store.list()[0].apply(&mut e);
        assert_eq!(e.effects[Effect::Sepia.index()].unwrap()[0], 1.0);
        // Brightness and Fill Light, from the first saved effects, become Exposure and Shadows.
        std::fs::write(&path, r#"{"version":1,"effects":[{"name":"Old","tuning":{"brightness":0.4,"fill_light":0.5,"contrast":9.0}}]}"#).unwrap();
        SavedEffects::load_from(Some(path)).list()[0].apply(&mut e);
        assert_eq!(e.tune, Tuning { exposure: 0.4, shadows: 0.3, contrast: 1.0, ..Default::default() });
        std::fs::remove_dir_all(dir).unwrap();
    }
}
