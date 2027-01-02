//! Copy Edits and Paste Edits: takes the settings of one photo's edits, panel by panel, to others.
//!
//! Only the panels that were chosen are replaced. Red-eye and retouch fixes belong to one spot in
//! one photo, so they are never copied and never removed.

use crate::disk_cache::DiskCache;
use crate::model::{PhotoItem, PhotoSource};
use crate::photo_edit::Edits;
use crate::saved_edits::{self, History, SaveJob, Saved};
use serde_json::Value;

/// Kept with the effects, but it belongs to Detail.
const SHARPEN: usize = crate::photo_edit::Effect::Sharpen as usize;

/// A part of the edits that is copied as a whole.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Panel {
    Shape,
    Basic,
    Light,
    Color,
    Detail,
    Effects,
    Frame,
}

impl Panel {
    pub const ALL: [Panel; 7] = [Panel::Shape, Panel::Basic, Panel::Light, Panel::Color, Panel::Detail, Panel::Effects, Panel::Frame];

    pub fn label(self) -> &'static str {
        match self {
            Panel::Shape => "Crop and straighten",
            Panel::Basic => "Basic Fixes",
            Panel::Light => "Light",
            Panel::Color => "Color",
            Panel::Detail => "Detail",
            Panel::Effects => "Effects",
            Panel::Frame => "Frame",
        }
    }

    /// Replaces this panel's settings in `to`. `raws` is whether both photos are RAW files, as
    /// Denoise RAW and the starting look mean nothing to others.
    fn put(self, from: &Edits, to: &mut Edits, raws: bool) {
        match self {
            Panel::Shape => {
                to.straighten = from.straighten;
                to.lines = from.lines.clone();
                to.crop = from.crop;
            }
            Panel::Basic => {
                to.auto_contrast = from.auto_contrast;
                to.auto_color = from.auto_color;
                if raws { to.camera_start = from.camera_start; }
            }
            Panel::Light => {
                let (f, t) = (&from.tune, &mut to.tune);
                (t.exposure, t.contrast, t.highlights) = (f.exposure, f.contrast, f.highlights);
                (t.shadows, t.whites, t.blacks) = (f.shadows, f.whites, f.blacks);
            }
            Panel::Color => {
                let (f, t) = (&from.tune, &mut to.tune);
                (t.temperature, t.tint, t.vibrance, t.saturation) = (f.temperature, f.tint, f.vibrance, f.saturation);
            }
            Panel::Detail => {
                let (f, t) = (&from.tune, &mut to.tune);
                (t.texture, t.clarity, t.dehaze) = (f.texture, f.clarity, f.dehaze);
                (t.noise, t.color_noise) = (f.noise, f.color_noise);
                to.effects[SHARPEN] = from.effects[SHARPEN];
                if raws { to.raw_denoise = from.raw_denoise; }
            }
            Panel::Effects => {
                let sharpen = to.effects[SHARPEN];
                to.effects = from.effects;
                to.effects[SHARPEN] = sharpen;
                to.focus = from.focus;
            }
            Panel::Frame => to.frame = from.frame.clone(),
        }
    }
}

/// The edits taken with Copy Edits, until PicCraft closes.
#[derive(Debug, Clone)]
pub struct Copied {
    /// The photo they come from.
    pub key: String,
    pub name: String,
    pub edits: Edits,
    pub raw: bool,
}

impl Copied {
    /// The panels that were used, each with a few words on what was done. `any_raw` is whether any
    /// of the photos to paste onto is a RAW file.
    pub fn used(&self, any_raw: bool) -> Vec<(Panel, String)> {
        let none = Edits::default();
        Panel::ALL.into_iter().filter_map(|panel| {
            let mut only = Edits::default();
            panel.put(&self.edits, &mut only, self.raw && any_raw);
            let changes = saved_edits::changes(&none, &only);
            (!changes.is_empty()).then(|| (panel, changes.join(", ")))
        }).collect()
    }

    /// Another photo's edits once these panels were pasted onto them.
    pub fn onto(&self, edits: &Edits, panels: &[Panel], raw: bool) -> Edits {
        let mut edits = edits.clone();
        for panel in panels { panel.put(&self.edits, &mut edits, self.raw && raw); }
        edits
    }
}

pub fn is_raw(photo: &PhotoItem) -> bool {
    let PhotoSource::Disk(path) = &photo.source;
    crate::scanner::is_raw_extension(path)
}

/// A photo to change, with what `.piccraft.json` says about it.
pub struct Target {
    pub photo: PhotoItem,
    pub saved: Option<Value>,
    pub rotation: u8,
}

#[derive(Debug, Clone)]
pub enum Change {
    Paste(Copied, Vec<Panel>),
    /// Goes back one step, in the photos that are still as they were pasted onto.
    Undo(Vec<Pasted>),
}

/// A photo that edits were pasted onto, and its edits right after that.
#[derive(Debug, Clone)]
pub struct Pasted {
    pub key: String,
    pub edits: Edits,
}

/// Changes one photo and saves it. `None` if it already looked that way. This draws the whole
/// photo, so it belongs on its own thread.
pub fn apply(
    target: &Target,
    change: &Change,
    disk: &DiskCache,
    previews: &crate::raw_settings::CameraPreviews,
) -> Result<Option<(Saved, Edits)>, String> {
    let PhotoSource::Disk(photo) = &target.photo.source;
    let version = target.photo.is_version();
    let seen = crate::file_meta::Stamp::of(photo);
    if seen.is_none() { return Err("The file can't be found".into()); }
    let picasa = disk.picasa_rotation_steps_for(photo);
    let find = if version { saved_edits::find_version } else { saved_edits::find };
    let found = find(photo, target.saved.as_ref(), picasa + target.rotation);
    if found.unreadable { return Err("It was edited in a newer PicCraft, which this one can't read".into()); }
    // Its steps would be lost without a word.
    if found.earlier.is_some() { return Err("Another program changed it after it was edited here. Open it in the Edit panel to choose what to keep".into()); }
    let open = found.open;
    let mut history = open.history;
    match change {
        Change::Paste(copied, panels) => {
            let mut edits = copied.onto(history.now(), panels, is_raw(&target.photo));
            saved_edits::pin_start(&mut edits, photo, previews);
            if edits == *history.now() { return Ok(None); }
            history = added(history, edits);
        }
        Change::Undo(pasted) => {
            let same = pasted.iter().any(|p| p.key == target.photo.key && p.edits == *history.now());
            if !same || history.at == 0 { return Err("It was edited again since. Use its History in the Edit panel".into()); }
            history.at -= 1;
        }
    }
    let job = SaveJob {
        photo: photo.clone(), seen, original: open.original, turn: open.turn,
        edits: saved_edits::with_camera_line(history.now().clone(), photo), history, record: open.record,
        picasa, rotation: target.rotation, camera_previews: previews.clone(), version,
    };
    match saved_edits::save(job) {
        Ok(saved) => { let now = saved.open.history.now().clone(); Ok(Some((saved, now))) }
        Err(saved_edits::Problem::Changed) => Err("Another program changed it just now".into()),
        Err(saved_edits::Problem::Failed(reason)) => Err(reason),
    }
}

/// One more step, which takes the place of any that were undone.
fn added(mut history: History, edits: Edits) -> History {
    history.states.truncate(history.at + 1);
    history.states.push(edits);
    history.at += 1;
    history
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::photo_edit::{Effect, Fix, FixKind, Frame};

    fn everything() -> Edits {
        let mut e = Edits { straighten: 1.5, crop: Some([0.1, 0.1, 0.9, 0.9]), auto_color: true, camera_start: Some(false), raw_denoise: 0.5, focus: Some([0.2, 0.3]), ..Default::default() };
        e.fixes.push(Fix { kind: FixKind::RedEye, at: [0.5, 0.5], radius: 0.01 });
        (e.tune.exposure, e.tune.shadows, e.tune.tint, e.tune.clarity) = (0.25, 0.3, 0.1, 0.2);
        e.effects[Effect::Sepia.index()] = Some(Effect::Sepia.start());
        e.frame = Some(Frame::default());
        e
    }

    fn copied(edits: Edits, raw: bool) -> Copied {
        Copied { key: "a".into(), name: "a".into(), edits, raw }
    }

    #[test]
    fn only_the_panels_in_use_are_listed_with_what_was_done() {
        let list = |c: &Copied, raw| c.used(raw).into_iter().map(|(p, t)| format!("{}: {t}", p.label())).collect::<Vec<_>>();
        let mut light = Edits::default();
        (light.tune.exposure, light.tune.shadows, light.tune.vibrance) = (0.25, 0.3, -0.1);
        assert_eq!(list(&copied(light, false), false), ["Light: Exposure +0.25, Shadows +30", "Color: Vibrance -10"]);

        let all = copied(everything(), true);
        assert_eq!(all.used(true).len(), Panel::ALL.len());
        assert_eq!(list(&all, true)[1], "Basic Fixes: Start from Plain RAW, Auto Color");
        assert_eq!(list(&all, true)[4], "Detail: Clarity +20, Denoise RAW +50");
        assert_eq!(list(&all, false)[1], "Basic Fixes: Auto Color", "RAW settings aren't offered for other photos");
        assert_eq!(list(&all, false)[4], "Detail: Clarity +20");

        // A red-eye fix alone leaves nothing to paste.
        let spots = Edits { fixes: everything().fixes, ..Default::default() };
        assert!(copied(spots, false).used(true).is_empty());
    }

    #[test]
    fn sharpen_goes_with_detail() {
        let on = |effect: Effect| { let mut e = Edits::default(); e.effects[effect.index()] = Some(effect.start()); e };
        let sharp = copied(on(Effect::Sharpen), false);
        assert_eq!(sharp.used(false), [(Panel::Detail, "Sharpen +50".to_string())]);
        // Pasting other effects leaves it, and pasting it leaves other effects.
        let got = copied(on(Effect::Sepia), false).onto(&on(Effect::Sharpen), &[Panel::Effects], false);
        assert!(got.effects[SHARPEN].is_some() && got.effects[Effect::Sepia.index()].is_some());
        assert_eq!(sharp.onto(&on(Effect::Sepia), &[Panel::Detail], false), got);
    }

    #[test]
    fn panels_that_are_not_ticked_and_spot_fixes_stay() {
        let mut own = Edits { crop: Some([0.0, 0.0, 0.5, 1.0]), raw_denoise: 0.9, ..Default::default() };
        own.fixes.push(Fix { kind: FixKind::Retouch, at: [0.1, 0.1], radius: 0.02 });
        (own.tune.contrast, own.tune.saturation) = (0.7, 0.6);

        let got = copied(everything(), true).onto(&own, &[Panel::Light, Panel::Detail], false);
        assert_eq!((got.tune.exposure, got.tune.shadows, got.tune.contrast), (0.25, 0.3, 0.0), "the whole panel is replaced");
        assert_eq!((got.tune.saturation, got.crop, &got.fixes, got.raw_denoise), (0.6, own.crop, &own.fixes, 0.9));
        assert_eq!(got.tune.clarity, 0.2);
        assert!(got.frame.is_none() && !got.auto_color);

        // Every panel together copies everything but the spots.
        let got = copied(everything(), true).onto(&own, &Panel::ALL, true);
        assert_eq!(got, Edits { fixes: own.fixes, ..everything() });
    }
}
