//! The picture work behind the Edit panel. Everything here takes pixels and returns new ones;
//! nothing reads or writes a file.
//!
//! The steps always run in the same order, whatever order the person used them in: spot fixes on
//! the original, straighten and crop, auto fixes, light and colour, effects, then the frame.

use serde::{Deserialize, Serialize};

type Rgb = [f32; 3];

/// A picture with red, green and blue from 0 to 1, as they are shown on screen.
#[derive(Clone)]
pub struct Pixels {
    pub w: usize,
    pub h: usize,
    pub px: Vec<Rgb>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FixKind {
    RedEye,
    Retouch,
}

/// A spot that was clicked, in the original picture.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Fix {
    pub kind: FixKind,
    /// From 0 to 1 across and down the original.
    pub at: [f32; 2],
    /// As a part of the original's longest side.
    pub radius: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    Sharpen,
    SoftFocus,
    Dramatic,
    Glow,
    Warm,
    BlackWhite,
    Infrared,
    Sepia,
    CrossProcess,
    Faded,
    TwoTone,
    Negative,
    Posterize,
    Pixelate,
    ZoomBlur,
    ToyCamera,
    Sketch,
    Halftone,
    Vignette,
    Grain,
}

/// How the panel sorts the effects into tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    /// Not an effect to people: its sliders are under Detail. It is still drawn and stored as one,
    /// so photos sharpened before it moved there stay the same.
    Detail,
    Light,
    Color,
    Art,
}

impl Effect {
    /// In the order they are applied.
    pub const ALL: [Effect; 20] = [
        Effect::Sharpen, Effect::SoftFocus, Effect::Dramatic, Effect::Glow, Effect::Warm,
        Effect::BlackWhite, Effect::Infrared, Effect::Sepia, Effect::CrossProcess, Effect::Faded,
        Effect::TwoTone, Effect::Negative, Effect::Posterize, Effect::Pixelate, Effect::ZoomBlur,
        Effect::ToyCamera, Effect::Sketch, Effect::Halftone, Effect::Vignette, Effect::Grain,
    ];

    /// Its place in `ALL`, and so in `Edits::effects`.
    pub fn index(self) -> usize {
        self as usize
    }

    pub fn group(self) -> Group {
        match self {
            Effect::Sharpen => Group::Detail,
            Effect::SoftFocus | Effect::ZoomBlur | Effect::Glow | Effect::Dramatic | Effect::Vignette => Group::Light,
            Effect::Warm | Effect::BlackWhite | Effect::Infrared | Effect::Sepia | Effect::CrossProcess
            | Effect::Faded | Effect::TwoTone | Effect::Negative => Group::Color,
            Effect::ToyCamera | Effect::Posterize | Effect::Pixelate | Effect::Sketch | Effect::Halftone | Effect::Grain => Group::Art,
        }
    }

    /// Whether it is listed under Effects.
    pub fn is_listed(self) -> bool {
        self.group() != Group::Detail
    }

    /// Whether it keeps a picked spot sharp. Two in use together share the spot.
    pub fn has_spot(self) -> bool {
        matches!(self, Effect::SoftFocus | Effect::ZoomBlur)
    }

    pub fn label(self) -> &'static str {
        match self {
            Effect::Sharpen => "Sharpen",
            Effect::SoftFocus => "Soft Focus",
            Effect::Glow => "Glow",
            Effect::Warm => "Warm",
            Effect::Dramatic => "Dramatic",
            Effect::Infrared => "Infrared",
            Effect::CrossProcess => "Cross Process",
            Effect::Faded => "Faded",
            Effect::TwoTone => "Two-Tone",
            Effect::Negative => "Negative",
            Effect::Posterize => "Posterize",
            Effect::Pixelate => "Pixelate",
            Effect::ZoomBlur => "Zoom Blur",
            Effect::ToyCamera => "Toy Camera",
            Effect::Sketch => "Pencil Sketch",
            Effect::Halftone => "Halftone",
            Effect::BlackWhite => "B&W",
            Effect::Sepia => "Sepia",
            Effect::Vignette => "Vignette",
            Effect::Grain => "Film Grain",
        }
    }

    pub fn controls(self) -> &'static [Control] {
        const fn way(label: &'static str, hint: &'static str, start: f32) -> Control {
            Control { label, hint, least: 0.0, start, hue: false }
        }
        /// Starts in the middle and goes both ways.
        const fn both(label: &'static str, hint: &'static str) -> Control {
            Control { label, hint, least: -1.0, start: 0.0, hue: false }
        }
        const fn hue(label: &'static str, hint: &'static str, start: f32) -> Control {
            Control { label, hint, least: 0.0, start, hue: true }
        }
        const STRENGTH: &str = "How strong the effect is";
        match self {
            Effect::Sharpen => const { &[
                way("Amount", "How much edges stand out", 0.5),
                way("Radius", "How wide an edge is. Low for fine detail, high for soft photos", 0.25),
                way("Threshold", "Leaves faint detail alone, such as noise and skin", 0.0),
            ] },
            Effect::SoftFocus => const { &[
                way("Strength", STRENGTH, 0.8),
                way("Radius", "How blurred the soft part is", 0.4),
                way("Sharp Area", "How much around the spot stays sharp. At 0 the whole photo is soft", 0.5),
            ] },
            Effect::Glow => const { &[
                way("Strength", STRENGTH, 0.5),
                way("Radius", "How far the light spreads", 0.4),
                way("Threshold", "At 0 everything glows. Higher, only the brightest parts do", 0.0),
            ] },
            Effect::Dramatic => const { &[
                way("Strength", "How much the texture and shape of things stand out", 0.5),
                way("Radius", "Low picks out fine texture, high whole shapes", 0.5),
                both("Color", "Weaker color to the left, stronger to the right"),
            ] },
            Effect::Infrared => const { &[
                way("Foliage", "How bright leaves and grass become, and how dark blue sky", 0.6),
                way("Glow", "How much the bright parts bloom", 0.4),
                both("Contrast", "Flatter to the left, stronger to the right"),
            ] },
            Effect::CrossProcess => const { &[
                way("Strength", STRENGTH, 0.6),
                both("Tone", "Greener to the left, bluer to the right"),
            ] },
            Effect::Faded => const { &[
                way("Strength", STRENGTH, 0.6),
                both("Tint", "Cooler to the left, warmer to the right"),
            ] },
            Effect::TwoTone => const { &[
                hue("Dark Color", "The color of the shadows", 0.62),
                hue("Light Color", "The color of the light parts", 0.11),
                both("Contrast", "Flatter to the left, stronger to the right"),
                way("Strength", "Lower lets some of the photo's own color through", 1.0),
            ] },
            Effect::Negative => const { &[
                way("Strength", STRENGTH, 1.0),
                way("Orange Base", "Takes away the orange of a scanned color negative", 0.0),
            ] },
            Effect::Posterize => const { &[
                way("Levels", "How many steps from dark to light", 0.3),
                way("Smoothness", "Joins small areas together", 0.3),
                way("Strength", STRENGTH, 1.0),
            ] },
            Effect::Pixelate => const { &[
                way("Size", "How large the squares are", 0.3),
                way("Strength", STRENGTH, 1.0),
            ] },
            Effect::ZoomBlur => const { &[
                way("Strength", "How far things streak away from the spot", 0.5),
                way("Sharp Area", "How much around the spot stays sharp", 0.3),
            ] },
            Effect::ToyCamera => const { &[
                way("Blurry Edges", "How soft the photo gets away from the middle, as through a plastic lens", 0.6),
                way("Dark Corners", "How dark the corners become", 0.65),
                way("Contrast", "Deeper blacks and brighter whites", 0.5),
                way("Grain", "How much film grain shows", 0.4),
                way("Color", "Black and white at 0, the photo's own colors higher up", 0.0),
            ] },
            Effect::Sketch => const { &[
                way("Line Width", "Fine lines, or broad soft ones", 0.3),
                way("Darkness", "How hard the pencil presses", 0.5),
                way("Color", "A gray pencil at 0, colored pencils higher up", 0.0),
            ] },
            Effect::Halftone => const { &[
                way("Dot Size", "How large the printed dots are", 0.25),
                way("Color", "Black dots at 0, dots in the photo's colors higher up", 0.0),
                way("Strength", "Lower lets the photo show through", 1.0),
            ] },
            Effect::Warm => const { &[
                way("Warmth", "How golden the photo becomes", 0.5),
                both("Tint", "Greener to the left, pinker to the right"),
            ] },
            Effect::BlackWhite => const { &[
                both("Reds", "Darkens reds to the left, brightens them to the right"),
                both("Greens", "Darkens greens to the left, brightens them to the right"),
                both("Blues", "Darkens blues, such as sky, to the left, brightens them to the right"),
                both("Contrast", "Flatter to the left, stronger to the right"),
                way("Strength", "Lower lets some of the color through", 1.0),
            ] },
            Effect::Sepia => const { &[
                way("Strength", STRENGTH, 0.7),
                both("Tone", "Redder to the left, yellower to the right"),
                way("Fade", "Washes out the blacks, like an old print", 0.0),
            ] },
            Effect::Vignette => const { &[
                Control { label: "Strength", hint: "Lightens the corners to the left, darkens them to the right", least: -1.0, start: 0.5, hue: false },
                way("Size", "How much of the middle is left alone", 0.4),
                way("Softness", "How gradually it fades in", 0.7),
            ] },
            Effect::Grain => const { &[
                way("Strength", STRENGTH, 0.4),
                way("Size", "How coarse the grain is", 0.2),
                way("Color", "Gray grain at 0, colored specks higher up", 0.0),
            ] },
        }
    }

    /// Where its controls start.
    pub fn start(self) -> Values {
        let mut values = [0.0; MOST_CONTROLS];
        for (v, c) in values.iter_mut().zip(self.controls()) { *v = c.start; }
        values
    }
}

/// Where the Warm effect puts Temperature.
pub const WARM: f32 = 0.4;

pub const MOST_CONTROLS: usize = 5;

/// One effect's settings, in the order of its `controls`. The rest are 0.
pub type Values = [f32; MOST_CONTROLS];

/// A slider of an effect. All of them end at 1.
pub struct Control {
    pub label: &'static str,
    pub hint: &'static str,
    /// 0, or -1 for one that goes both ways.
    pub least: f32,
    pub start: f32,
    /// It chooses a colour from around the rainbow.
    pub hue: bool,
}

/// The colour for a place around the rainbow, from 0 to 1.
pub fn hue_color(hue: f32, saturation: f32, value: f32) -> [f32; 3] {
    [0.0, 2.0 / 3.0, 1.0 / 3.0].map(|shift| {
        let away = (((hue + shift).fract() * 6.0 - 3.0).abs() - 1.0).clamp(0.0, 1.0);
        value * (1.0 - saturation + saturation * away)
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum FrameStyle {
    #[default]
    Border,
    Mat,
    Instant,
    /// A thin line on a softly lit background, with the camera settings below the photo.
    Showcase,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Frame {
    pub style: FrameStyle,
    /// 0 to 1.
    pub width: f32,
    pub color: [u8; 3],
    /// Border: a second one around the first. Showcase: the thin line. 0 is none.
    #[serde(default)]
    pub outer_width: f32,
    #[serde(default)]
    pub outer_color: [u8; 3],
    /// Instant and Showcase. The window draws the words; `render` leaves room for them.
    #[serde(default)]
    pub caption: Caption,
    /// The sides of the print the whole picture is shaped for, in inches. `None` follows the photo.
    #[serde(default)]
    pub size: Option<[f32; 2]>,
    /// The print stands when the photo lies, or the other way round.
    #[serde(default)]
    pub turned: bool,
    /// Showcase only: how much lighter the middle of the background is, from 0 to 1.
    #[serde(default)]
    pub glow: f32,
    /// Showcase only: the aperture, focal length, shutter speed and ISO take the first line.
    #[serde(default)]
    pub camera_line: bool,
}

impl Frame {
    /// Whether a line of the user's own goes below the camera settings, or below another line.
    pub fn has_two_lines(&self) -> bool {
        let used = |line: &String| !line.trim().is_empty();
        used(&self.caption.lines[1]) || (self.camera_line && used(&self.caption.lines[0]))
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Caption {
    pub lines: [String; 2],
    /// The name of a font on this computer.
    pub font: String,
    /// 0 to 1.
    pub size: f32,
    pub color: [u8; 3],
}

/// The most stops Exposure goes each way.
pub const MOST_STOPS: f32 = 3.0;

/// The sliders under Light, Color and Detail. All go from -1 to 1 with 0 in the middle, except
/// Exposure, which is in stops.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(from = "StoredTuning")]
pub struct Tuning {
    pub exposure: f32,
    pub contrast: f32,
    pub highlights: f32,
    pub shadows: f32,
    pub whites: f32,
    pub blacks: f32,
    pub temperature: f32,
    pub tint: f32,
    pub vibrance: f32,
    pub saturation: f32,
    pub texture: f32,
    pub clarity: f32,
    pub dehaze: f32,
    /// These two go from 0 to 1, and `noise_reduction.rs` acts on them before anything else is done.
    pub noise: f32,
    pub color_noise: f32,
}

/// As read from saved effects. The first ones had Brightness and Fill Light, which are now covered
/// by Exposure and Shadows.
#[derive(Default, Deserialize)]
#[serde(default)]
struct StoredTuning {
    brightness: f32,
    fill_light: f32,
    exposure: f32,
    contrast: f32,
    highlights: f32,
    shadows: f32,
    whites: f32,
    blacks: f32,
    temperature: f32,
    tint: f32,
    vibrance: f32,
    saturation: f32,
    texture: f32,
    clarity: f32,
    dehaze: f32,
    noise: f32,
    color_noise: f32,
}

impl From<StoredTuning> for Tuning {
    fn from(s: StoredTuning) -> Self {
        Self {
            exposure: s.exposure + s.brightness, shadows: s.shadows + 0.6 * s.fill_light,
            contrast: s.contrast, highlights: s.highlights, whites: s.whites, blacks: s.blacks,
            temperature: s.temperature, tint: s.tint, vibrance: s.vibrance, saturation: s.saturation,
            texture: s.texture, clarity: s.clarity, dehaze: s.dehaze,
            noise: s.noise, color_noise: s.color_noise,
        }
        .in_range()
    }
}

impl Tuning {
    fn in_range(self) -> Self {
        let both = |v: f32| v.clamp(-1.0, 1.0);
        Self {
            exposure: self.exposure.clamp(-MOST_STOPS, MOST_STOPS),
            contrast: both(self.contrast), highlights: both(self.highlights), shadows: both(self.shadows),
            whites: both(self.whites), blacks: both(self.blacks), temperature: both(self.temperature),
            tint: both(self.tint), vibrance: both(self.vibrance), saturation: both(self.saturation),
            texture: both(self.texture), clarity: both(self.clarity), dehaze: both(self.dehaze),
            noise: self.noise.clamp(0.0, 1.0), color_noise: self.color_noise.clamp(0.0, 1.0),
        }
    }

    /// How much Temperature and Tint strengthen red, green and blue.
    pub fn gain(&self) -> Rgb {
        let (warm, tint) = (self.temperature, self.tint);
        [(1.0 + 0.22 * warm) * (1.0 + TINT[0] * tint), (1.0 + 0.02 * warm) * (1.0 - TINT[1] * tint), (1.0 - 0.22 * warm) * (1.0 + TINT[0] * tint)]
    }
}

/// What Tint adds to red and blue, and takes from green.
const TINT: [f32; 2] = [0.12, 0.18];

/// The Temperature and Tint that make a clicked place grey. `at` is in the original, from 0 to 1.
/// `None` where it is too dark or too bright to tell.
pub fn neutral(original: &Pixels, edits: &Edits, at: [f32; 2]) -> Option<(f32, f32)> {
    let (x, y) = ((at[0] * original.w as f32) as isize, (at[1] * original.h as f32) as isize);
    let mut sum = [0.0; 3];
    for dy in -1..=1 {
        for dx in -1..=1 {
            let p = original.get(x + dx, y + dy);
            for c in 0..3 { sum[c] += p[c] / 9.0; }
        }
    }
    if sum.iter().any(|v| *v < 0.03) || sum.iter().all(|v| *v > 0.98) { return None; }
    if edits.auto_color {
        let gain = color_balance(original);
        for c in 0..3 { sum[c] *= gain[c]; }
    }
    let [r, g, b] = sum;
    // Tint changes red and blue alike, so only Temperature can bring those two together.
    let warm = ((b - r) / (b + r) / 0.22).clamp(-1.0, 1.0);
    let (rb, g) = ((r * (1.0 + 0.22 * warm) + b * (1.0 - 0.22 * warm)) / 2.0, g * (1.0 + 0.02 * warm));
    Some((warm, ((g - rb) / (TINT[0] * rb + TINT[1] * g)).clamp(-1.0, 1.0)))
}

/// The two ends of a drawn line, from 0 to 1 across and down the original.
pub type Line = [[f32; 2]; 2];

/// Which end of the tones to look for lost detail in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Clipping {
    Highlights,
    Shadows,
}

/// Everything done to one photo. The default changes nothing. `saved_edits.rs` stores it.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Edits {
    pub fixes: Vec<Fix>,
    /// Degrees clockwise, after what `lines` do.
    pub straighten: f32,
    /// Lines drawn along things that should be level or upright. One turns the picture. Two also take
    /// out the skew or the perspective between them.
    pub lines: Vec<Line>,
    /// Left, top, right and bottom, from 0 to 1 of the straightened picture.
    pub crop: Option<[f32; 4]>,
    pub auto_contrast: bool,
    pub auto_color: bool,
    pub tune: Tuning,
    /// The settings of each effect in use, in the order of `Effect::ALL`.
    #[serde(with = "crate::saved_edits::by_name")]
    pub effects: [Option<Values>; Effect::ALL.len()],
    /// The spot Soft Focus and Zoom Blur keep sharp, from 0 to 1 across and down the original. The middle if not
    /// picked.
    pub focus: Option<[f32; 2]>,
    pub frame: Option<Frame>,
    /// Show where detail is lost instead of the photo. Only for looking, never for a copy.
    #[serde(skip)]
    pub clipping: Option<Clipping>,
    /// For a RAW: start from the camera's own picture (`true`) or from the sensor data, in place of
    /// what RAW Settings says.
    pub camera_start: Option<bool>,
    /// How much of the RAW cleaned by `raw_denoise` to use, from 0 to 1. Mixed in before `render`.
    pub raw_denoise: f32,
}

impl Edits {
    /// The same edits for the photo turned clockwise by this many quarter turns.
    pub fn turned(&self, quarters: u8) -> Edits {
        let mut e = self.clone();
        for _ in 0..quarters % 4 {
            let turn = |[x, y]: [f32; 2]| [1.0 - y, x];
            for fix in &mut e.fixes { fix.at = turn(fix.at); }
            for line in &mut e.lines { *line = line.map(turn); }
            e.focus = e.focus.map(turn);
            e.crop = e.crop.map(|[l, t, r, b]| [1.0 - b, l, 1.0 - t, r]);
        }
        e
    }

    pub fn is_none(&self) -> bool {
        *self == Self::default()
    }

    /// Only what moves things about, so a "before" picture lines up with the edited one.
    pub fn geometry(&self) -> Edits {
        Edits { straighten: self.straighten, lines: self.lines.clone(), crop: self.crop, camera_start: self.camera_start, ..Default::default() }
    }

    /// How far the photo is turned, in degrees, by the slider or by one line. More lines also take out
    /// skew, which no angle describes, so for them it is only what the slider adds.
    pub fn angle(&self, size: (usize, usize)) -> f32 {
        let line = match &self.lines[..] {
            [_] => put_right(&self.lines, size.0 as f32, size.1 as f32).map_or(0.0, |m| m[0][1].atan2(m[0][0]).to_degrees()),
            _ => 0.0,
        };
        self.straighten + line
    }

    /// Whether the picture can be put right by these lines without losing most of it.
    pub fn lines_fit(lines: &[Line], size: (usize, usize)) -> bool {
        let (w, h) = (size.0 as f32, size.1 as f32);
        put_right(lines, w, h).is_some_and(|m| room_for(&m, w, h).is_some_and(|zoom| zoom < 3.0))
    }

    /// Whether lines all run level (`true`) or all upright (`false`). `None` if they differ.
    pub fn all_one_way(lines: &[Line], size: (usize, usize)) -> Option<bool> {
        let level = |[a, b]: &Line| (b[0] - a[0]).abs() * size.0 as f32 >= (b[1] - a[1]).abs() * size.1 as f32;
        let first = level(lines.first()?);
        lines.iter().all(|line| level(line) == first).then_some(first)
    }

    /// Finds the place in the original (0 to 1 across and down) under a place in the edited
    /// picture, not counting its frame. `size` is the original's.
    pub fn to_original(&self, at: [f32; 2], size: (usize, usize)) -> [f32; 2] {
        let (w, h) = (size.0 as f32, size.1 as f32);
        let [x, y] = Turn::new(self, w, h).source(at);
        [x / w, y / h]
    }

    /// The other way round. A place that was cropped off is below 0 or above 1.
    pub fn from_original(&self, at: [f32; 2], size: (usize, usize)) -> [f32; 2] {
        let (w, h) = (size.0 as f32, size.1 as f32);
        Turn::new(self, w, h).result([at[0] * w, at[1] * h])
    }
}

pub struct Rendered {
    pub pixels: Pixels,
    /// Where the photo sits inside its frame, from 0 to 1.
    pub inner: [f32; 4],
    /// Of the photo, without its frame.
    pub histogram: Histogram,
}

pub const HISTOGRAM_BARS: usize = 128;

/// How much of the picture has each level of red, green and blue, dark to light.
#[derive(Debug, Clone, PartialEq)]
pub struct Histogram(pub [[f32; HISTOGRAM_BARS]; 3]);

impl Histogram {
    pub fn of(img: &Pixels) -> Self {
        let mut bars = [[0.0; HISTOGRAM_BARS]; 3];
        // An odd step, so it doesn't fall on the same columns of every row.
        let step = if img.px.len() > 300_000 { 7 } else { 1 };
        let share = step as f32 / img.px.len().max(1) as f32;
        for p in img.px.iter().step_by(step) {
            for c in 0..3 {
                bars[c][((p[c].clamp(0.0, 1.0) * HISTOGRAM_BARS as f32) as usize).min(HISTOGRAM_BARS - 1)] += share;
            }
        }
        Self(bars)
    }
}

/// Everything but noise reduction, which comes first and is kept between changes, as it is slower.
pub fn render(original: &Pixels, edits: &Edits) -> Rendered {
    if edits.fixes.is_empty() {
        let size = (original.w, original.h);
        return finish(turn_and_crop(original, edits).unwrap_or_else(|| original.clone()), edits, size);
    }
    render_own(original.clone(), edits)
}

/// The same, done in the picture itself where it can be. A full-size photo is 12 bytes a pixel here.
pub fn render_own(mut original: Pixels, edits: &Edits) -> Rendered {
    for fix in &edits.fixes {
        match fix.kind {
            FixKind::RedEye => fix_red_eye(&mut original, fix),
            FixKind::Retouch => retouch(&mut original, fix),
        }
    }
    let size = (original.w, original.h);
    let turned = turn_and_crop(&original, edits);
    finish(if let Some(turned) = turned { drop(original); turned } else { original }, edits, size)
}

/// Everything after the photo was turned and cropped. `size` is what it had before.
fn finish(mut picture: Pixels, edits: &Edits, size: (usize, usize)) -> Rendered {
    let lost = adjust(&mut picture, edits);
    if let Some(end) = edits.clipping {
        let histogram = Histogram::of(&picture);
        show_clipping(&mut picture, end, &lost);
        let (pixels, inner) = match &edits.frame {
            Some(frame) => add_frame(picture, frame),
            None => (picture, [0.0, 0.0, 1.0, 1.0]),
        };
        return Rendered { pixels, inner, histogram };
    }
    let focus = edits.focus.map_or([0.5, 0.5], |at| edits.from_original(at, size));
    for (effect, values) in Effect::ALL.iter().zip(&edits.effects) {
        if let Some(values) = values {
            apply_effect(&mut picture, *effect, values, focus);
        }
    }
    let histogram = Histogram::of(&picture);
    let (pixels, inner) = match &edits.frame {
        Some(frame) => add_frame(picture, frame),
        None => (picture, [0.0, 0.0, 1.0, 1.0]),
    };
    Rendered { pixels, inner, histogram }
}

impl Pixels {
    /// Part of the way (0 to 1) from this picture to another of the same size.
    pub fn toward(&self, other: &Pixels, amount: f32) -> Pixels {
        let mut out = self.clone();
        each_row(&mut out.px, self.w, |y, row| for (p, q) in row.iter_mut().zip(&other.px[y * self.w..]) {
            for c in 0..3 { p[c] += (q[c] - p[c]) * amount; }
        });
        out
    }

    pub fn from_rgba(w: usize, h: usize, rgba: impl Iterator<Item = [u8; 4]>) -> Self {
        let px = rgba.map(|p| [0, 1, 2].map(|c| f32::from(p[c]) / 255.0)).collect();
        Self { w, h, px }
    }

    pub fn from_image(img: &image::RgbImage) -> Self {
        let px = img.pixels().map(|p| p.0.map(|v| f32::from(v) / 255.0)).collect();
        Self { w: img.width() as usize, h: img.height() as usize, px }
    }

    /// Paints `color` over a pixel, from not at all (0) to fully (1).
    pub fn paint(&mut self, x: usize, y: usize, color: [f32; 3], strength: f32) {
        if x < self.w && y < self.h {
            let p = &mut self.px[y * self.w + x];
            *p = mix(*p, color, strength);
        }
    }

    pub fn to_rgb8(&self) -> Vec<[u8; 3]> {
        self.px.iter().map(|p| p.map(|v| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8)).collect()
    }

    fn short_side(&self) -> f32 {
        self.w.min(self.h) as f32
    }

    fn get(&self, x: isize, y: isize) -> Rgb {
        let x = x.clamp(0, self.w as isize - 1) as usize;
        let y = y.clamp(0, self.h as isize - 1) as usize;
        self.px[y * self.w + x]
    }

    /// The colour between pixels. A pixel's centre is at a half.
    fn sample(&self, x: f32, y: f32) -> Rgb {
        let (x, y) = (x - 0.5, y - 0.5);
        let (x0, y0) = (x.floor(), y.floor());
        let (fx, fy) = (x - x0, y - y0);
        let (x0, y0) = (x0 as isize, y0 as isize);
        let top = mix(self.get(x0, y0), self.get(x0 + 1, y0), fx);
        let bottom = mix(self.get(x0, y0 + 1), self.get(x0 + 1, y0 + 1), fx);
        mix(top, bottom, fy)
    }

    /// A smaller copy, for the effect buttons.
    pub fn shrink(&self, edge: usize) -> Pixels {
        let step = (self.w.max(self.h) as f32 / edge as f32).max(1.0);
        let small = blur(self, step * 0.4);
        let (w, h) = (((self.w as f32 / step) as usize).max(1), ((self.h as f32 / step) as usize).max(1));
        let px = (0..h).flat_map(|y| (0..w).map(move |x| (x, y)))
            .map(|(x, y)| small.sample((x as f32 + 0.5) * step, (y as f32 + 0.5) * step)).collect();
        Pixels { w, h, px }
    }
}

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    [0, 1, 2].map(|c| a[c] + (b[c] - a[c]) * t)
}

fn luma(p: Rgb) -> f32 {
    0.299 * p[0] + 0.587 * p[1] + 0.114 * p[2]
}

/// 0 below `from`, 1 above `to`, and a smooth climb between them.
fn smoothstep(from: f32, to: f32, v: f32) -> f32 {
    let t = ((v - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Runs `work` on each row, sharing the rows between the processor's cores.
pub(crate) fn each_row(px: &mut [Rgb], w: usize, work: impl Fn(usize, &mut [Rgb]) + Sync) {
    if w == 0 || px.is_empty() {
        return;
    }
    // One core stays free for the window.
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get().saturating_sub(1).clamp(1, 12));
    let rows = (px.len() / w).div_ceil(cores).max(1);
    let work = &work;
    std::thread::scope(|scope| {
        for (part, chunk) in px.chunks_mut(rows * w).enumerate() {
            scope.spawn(move || {
                for (i, row) in chunk.chunks_mut(w).enumerate() {
                    work(part * rows + i, row);
                }
            });
        }
    });
}

type Matrix = [[f32; 3]; 3];

/// Where a matrix puts a point, or `None` for one beyond the horizon.
fn moved(m: &Matrix, [x, y]: [f32; 2]) -> Option<[f32; 2]> {
    let [a, b, c] = [0, 1, 2].map(|i| m[i][0] * x + m[i][1] * y + m[i][2]);
    (c > 0.05).then(|| [a / c, b / c])
}

fn times(a: &Matrix, b: &Matrix) -> Matrix {
    [0, 1, 2].map(|i| [0, 1, 2].map(|j| (0..3).map(|k| a[i][k] * b[k][j]).sum()))
}

fn inverse(m: &Matrix) -> Matrix {
    let part = |r: usize, c: usize| {
        let (r1, r2, c1, c2) = ((r + 1) % 3, (r + 2) % 3, (c + 1) % 3, (c + 2) % 3);
        m[r1][c1] * m[r2][c2] - m[r1][c2] * m[r2][c1]
    };
    let whole: f32 = (0..3).map(|c| m[0][c] * part(0, c)).sum();
    [0, 1, 2].map(|i| [0, 1, 2].map(|j| part(j, i) / whole))
}

/// The matrix from the picture put right by these lines back to the original. Both are measured in
/// pixels from the middle. `None` when the lines can't both be put right.
fn put_right(lines: &[Line], w: f32, h: f32) -> Option<Matrix> {
    let ends = |line: &Line| line.map(|[x, y]| [(x - 0.5) * w, (y - 0.5) * h]);
    // Which way a line runs, pointing right or down, and whether it should be level.
    let way = |line: &Line| {
        let [a, b] = ends(line);
        let (x, y) = (b[0] - a[0], b[1] - a[1]);
        let level = x.abs() >= y.abs();
        let long = x.hypot(y).max(1e-6) * if (level && x < 0.0) || (!level && y < 0.0) { -1.0 } else { 1.0 };
        ([x / long, y / long], level)
    };
    // `x` and `y` are the directions in the original that become level and upright.
    let from_axes = |x: [f32; 2], y: [f32; 2]| [[x[0], y[0], 0.0], [x[1], y[1], 0.0], [0.0, 0.0, 1.0]];
    let turned = |d: [f32; 2], level: bool| if level { from_axes(d, [-d[1], d[0]]) } else { from_axes([d[1], -d[0]], d) };
    match lines {
        [] => Some(from_axes([1.0, 0.0], [0.0, 1.0])),
        [one] => { let (d, level) = way(one); Some(turned(d, level)) }
        [one, two, three, ..] => {
            // Two run the same way. They are put right first, and the other one then gets a right
            // angle to them.
            let level = [one, two, three].map(|line| way(line).1);
            let (pair, other, pair_level) = if level[0] == level[1] { ([*one, *two], three, level[0]) }
                else if level[0] == level[2] { ([*one, *three], two, level[0]) }
                else { ([*two, *three], one, level[1]) };
            // Three the same way say nothing about a right angle, and seldom meet in one point.
            if way(other).1 == pair_level { return None; }
            let first = put_right(&pair, w, h)?;
            let there = inverse(&first);
            let [Some(a), Some(b)] = ends(other).map(|end| moved(&there, end)) else { return None };
            let (x, y) = (b[0] - a[0], b[1] - a[1]);
            let long = x.hypot(y).max(1e-6) * if (if pair_level { y } else { x }) < 0.0 { -1.0 } else { 1.0 };
            let d = [x / long, y / long];
            // Nearly the same direction can't become a right angle.
            if (if pair_level { d[1] } else { d[0] }) <= 0.5 { return None; }
            Some(times(&first, &if pair_level { from_axes([1.0, 0.0], d) } else { from_axes(d, [0.0, 1.0]) }))
        }
        [one, two] => {
            let ((a, a_level), (b, b_level)) = (way(one), way(two));
            if a_level != b_level {
                let (x, y) = if a_level { (a, b) } else { (b, a) };
                // Nearly the same direction can't become a right angle.
                return (x[0] * y[1] - x[1] * y[0] > 0.5).then(|| from_axes(x, y));
            }
            // Both should be upright, or both level: the point where they meet goes endlessly far away.
            let size = w.max(h);
            let through = |line: &Line| {
                let [p, q] = ends(line).map(|e| e.map(|v| v / size));
                [p[1] - q[1], q[0] - p[0], p[0] * q[1] - p[1] * q[0]]
            };
            let (m, n) = (through(one), through(two));
            let [x, y, near] = [m[1] * n[2] - m[2] * n[1], m[2] * n[0] - m[0] * n[2], m[0] * n[1] - m[1] * n[0]];
            let mut far = x.hypot(y);
            // The same line twice says nothing about where they meet.
            if far < 1e-6 { return None; }
            if (if a_level { x } else { y }) < 0.0 { far = -far; }
            let lean = near / far / size;
            // They meet in or near the picture, which no camera angle explains.
            if (lean * size).abs() > 1.4 { return None; }
            let mut back = from_axes([1.0, 0.0], [0.0, 1.0]);
            back[2][usize::from(!a_level)] = lean;
            Some(times(&turned([x / far, y / far], a_level), &back))
        }
    }
}

/// How much to enlarge so that the whole result is covered by the original.
fn room_for(m: &Matrix, w: f32, h: f32) -> Option<f32> {
    let covered = |zoom: f32| [[-1.0, -1.0], [1.0, -1.0], [-1.0, 1.0], [1.0, 1.0]].iter().all(|[x, y]| {
        moved(m, [x * w / 2.0 / zoom, y * h / 2.0 / zoom]).is_some_and(|[x, y]| x.abs() <= w / 2.0 && y.abs() <= h / 2.0)
    });
    let (mut small, mut large) = (0.5, 20.0);
    if !covered(large) { return None; }
    for _ in 0..30 {
        let middle = (small + large) / 2.0;
        if covered(middle) { large = middle } else { small = middle }
    }
    Some(large)
}

/// Maps the cropped, straightened picture back to the original.
struct Turn {
    crop: [f32; 4],
    /// From the result to the original, both in pixels from the middle.
    back: Matrix,
    there: Matrix,
    w: f32,
    h: f32,
}

impl Turn {
    fn new(edits: &Edits, w: f32, h: f32) -> Self {
        let (sin, cos) = edits.straighten.to_radians().sin_cos();
        let turn = [[cos, sin, 0.0], [-sin, cos, 0.0], [0.0, 0.0, 1.0]];
        let mut back = turn;
        // Enlarged just enough to leave no empty corners.
        let mut zoom = cos + sin.abs() * (w / h).max(h / w);
        if !edits.lines.is_empty() {
            let lined = put_right(&edits.lines, w, h).map(|m| times(&m, &turn));
            if let Some((m, room)) = lined.and_then(|m| Some((m, room_for(&m, w, h)?))) { (back, zoom) = (m, room); }
        }
        for row in &mut back { for v in &mut row[..2] { *v /= zoom; } }
        Self { crop: edits.crop.unwrap_or([0.0, 0.0, 1.0, 1.0]), there: inverse(&back), back, w, h }
    }

    /// `at` is from 0 to 1 of the result. Returns pixels of the original.
    fn source(&self, at: [f32; 2]) -> [f32; 2] {
        let [x0, y0, x1, y1] = self.crop;
        let x = (x0 + at[0] * (x1 - x0) - 0.5) * self.w;
        let y = (y0 + at[1] * (y1 - y0) - 0.5) * self.h;
        let [x, y] = moved(&self.back, [x, y]).unwrap_or_default();
        [x + self.w / 2.0, y + self.h / 2.0]
    }

    /// The other way round: pixels of the original to 0 to 1 of the result.
    fn result(&self, at: [f32; 2]) -> [f32; 2] {
        let [x0, y0, x1, y1] = self.crop;
        let [x, y] = moved(&self.there, [at[0] - self.w / 2.0, at[1] - self.h / 2.0]).unwrap_or_default();
        [(x / self.w + 0.5 - x0) / (x1 - x0), (y / self.h + 0.5 - y0) / (y1 - y0)]
    }
}

/// `None` if there is nothing to do.
fn turn_and_crop(src: &Pixels, edits: &Edits) -> Option<Pixels> {
    if edits.crop.is_none() && edits.straighten == 0.0 && edits.lines.is_empty() {
        return None;
    }
    let turn = Turn::new(edits, src.w as f32, src.h as f32);
    let [x0, y0, x1, y1] = turn.crop;
    let w = (((x1 - x0) * src.w as f32).round() as usize).max(1);
    let h = (((y1 - y0) * src.h as f32).round() as usize).max(1);
    let mut px = vec![[0.0; 3]; w * h];
    each_row(&mut px, w, |y, row| {
        let v = (y as f32 + 0.5) / h as f32;
        for (x, p) in row.iter_mut().enumerate() {
            let [sx, sy] = turn.source([(x as f32 + 0.5) / w as f32, v]);
            *p = src.sample(sx, sy);
        }
    });
    Some(Pixels { w, h, px })
}

/// How much to multiply each colour by so the picture averages to grey, held back so that a
/// sunset or a green field isn't turned grey.
fn color_balance(img: &Pixels) -> Rgb {
    let mut sum = [0.0f64; 3];
    for p in img.px.iter().step_by(7).filter(|p| (0.08..0.94).contains(&luma(**p))) {
        for c in 0..3 { sum[c] += f64::from(p[c]); }
    }
    let grey = (sum[0] + sum[1] + sum[2]) / 3.0;
    if grey <= 0.0 {
        return [1.0; 3];
    }
    sum.map(|s| ((grey / s.max(1e-6)).clamp(0.72, 1.4) as f32).powf(0.75))
}

/// The darkest and lightest levels to stretch to black and white.
fn contrast_range(img: &Pixels, gain: Rgb) -> (f32, f32) {
    let mut counts = [0usize; 256];
    let mut total = 0;
    for p in img.px.iter().step_by(5) {
        let l = luma([0, 1, 2].map(|c| (p[c] * gain[c]).min(1.0)));
        counts[(l * 255.0) as usize] += 1;
        total += 1;
    }
    let level = |part: f32| {
        let mut left = (total as f32 * part) as usize;
        counts.iter().position(|&n| {
            let here = left < n;
            left = left.saturating_sub(n);
            here
        }).unwrap_or(255) as f32 / 255.0
    };
    // A fog or night scene is only stretched so far.
    (level(0.004).min(0.3), level(0.996).max(0.55))
}

/// Where Shadows stops: just past middle gray. Lighter tones are not touched at all.
const SHADOWS_END: f32 = 0.55;

/// Darkens only the darker tones, and keeps black.
fn shade(l: f32, amount: f32) -> f32 {
    let u = (l / SHADOWS_END).clamp(0.0, 1.0);
    l * (1.0 - 0.85 * amount * (1.0 - u * u).powi(2))
}

/// Brightens only the darker tones, and keeps black. The most is at about a third of the way up
/// to `SHADOWS_END`.
fn lift(l: f32, amount: f32) -> f32 {
    let u = (l / SHADOWS_END).clamp(0.0, 1.0);
    // Past 3 the tones above the brightened ones would change places with them.
    l * (1.0 + 2.1 * amount * (1.0 - u).powi(2))
}

/// Brightens the lighter tones and keeps black and white.
fn raise(l: f32, amount: f32) -> f32 {
    if l <= 0.0 || l > 1.0 { return l; }
    1.0 - (1.0 - l).powf(1.0 + 1.2 * amount * l)
}

/// Darkens only the lighter tones, down to a light grey for white. What was past white, as far as it
/// comes back below it, has its detail again.
fn lower(l: f32, amount: f32) -> f32 {
    l - 0.24 * amount * smoothstep(0.45, 1.0, l)
}

/// Makes the tones around the middle steeper (above 0) or flatter. Steeper keeps black and white.
fn contrast(v: f32, amount: f32) -> f32 {
    if v >= 1.0 && amount > 0.0 { return v; }
    if amount <= 0.0 {
        return 0.5 + (v - 0.5) * (1.0 + 0.7 * amount);
    }
    let steep = 1.0 + 1.2 * amount;
    if v < 0.5 { 0.5 * (2.0 * v).powf(steep) } else { 1.0 - 0.5 * (2.0 - 2.0 * v).powf(steep) }
}

/// Haze adds the same pale light everywhere, so even the darkest colour nearby is pale. That much
/// is taken away (above 0) or added.
fn dehaze(img: &mut Pixels, amount: f32) {
    let w = img.w;
    let mut low = img.clone();
    each_row(&mut low.px, w, |_, row| for p in row { *p = [p[0].min(p[1]).min(p[2]); 3]; });
    // The colour of the haze is that of the palest places.
    let mut levels: Vec<f32> = low.px.iter().step_by(11).map(|p| p[0]).collect();
    levels.sort_by(f32::total_cmp);
    let pale = levels[(levels.len() * 99 / 100).min(levels.len() - 1)];
    let (mut sum, mut count) = ([0.0f64; 3], 0.0);
    for (p, _) in img.px.iter().zip(&low.px).step_by(11).filter(|(_, l)| l[0] >= pale) {
        for c in 0..3 { sum[c] += f64::from(p[c]); }
        count += 1.0;
    }
    // Haze is pale even when nothing in the photo is quite lost in it.
    let haze = sum.map(|s| ((s / f64::max(count, 1.0)) as f32).max(0.75));
    if amount < 0.0 {
        each_row(&mut img.px, w, |_, row| for p in row { *p = mix(*p, haze, -0.6 * amount); });
        return;
    }
    let around = blur(&low, img.short_side() * 0.02);
    let brightest = haze.iter().cloned().fold(0.0, f32::max);
    each_row(&mut img.px, w, |y, row| {
        for (x, p) in row.iter_mut().enumerate() {
            let i = y * w + x;
            // The lower of the two, so nothing beside a pale area turns black.
            let veil = around.px[i][0].min(low.px[i][0]) / brightest;
            let through = (1.0 - 0.8 * amount * veil).max(0.25);
            *p = [0, 1, 2].map(|c| ((p[c] - haze[c]) / through + haze[c]).clamp(0.0, 1.0));
        }
    });
}

/// Returns which colours went past black or white, as 1 for each, when `clipping` asks for it.
fn adjust(img: &mut Pixels, e: &Edits) -> Vec<Rgb> {
    let mut lost = Vec::new();
    let t = &e.tune;
    if t.dehaze != 0.0 { dehaze(img, t.dehaze); }
    let by_pixel = Tuning { dehaze: 0.0, texture: 0.0, clarity: 0.0, noise: 0.0, color_noise: 0.0, ..*t };
    if e.auto_color || e.auto_contrast || by_pixel != Tuning::default() { lost = light_and_color(img, e); }
    // Fine detail first, then larger shapes.
    if t.texture != 0.0 { let side = img.short_side(); texture(img, t.texture, side); }
    if t.clarity != 0.0 { local_contrast(img, t.clarity, img.short_side() * 0.035, 0.35); }
    lost
}

/// Texture, for a picture or a part cut from one. `short_side` is that of the whole picture.
pub fn texture(img: &mut Pixels, amount: f32, short_side: f32) {
    if amount != 0.0 { local_contrast(img, amount, short_side.max(1000.0) * 0.004, 0.12); }
}

/// Highlights: black, with each colour that is as bright as it can be. Shadows: white, without each
/// colour that is as dark as it can be. `lost` went past the end on the way, even if a later step
/// made it an ordinary tone again.
fn show_clipping(img: &mut Pixels, end: Clipping, lost: &[Rgb]) {
    let w = img.w;
    each_row(&mut img.px, w, |y, row| for (x, p) in row.iter_mut().enumerate() {
        let lost = lost.get(y * w + x).copied().unwrap_or_default();
        *p = [0, 1, 2].map(|c| match end {
            Clipping::Highlights => f32::from(lost[c] > 0.0 || p[c] > 254.5 / 255.0),
            Clipping::Shadows => f32::from(lost[c] == 0.0 && p[c] >= 0.5 / 255.0),
        });
    });
}

/// Highlights near the middle of its slider moves the tones little, so that small changes are easy
/// to make. Brightening also stops short, as light tones soon run out of room.
fn gentle(amount: f32) -> f32 {
    let eased = amount * (0.1 + 0.9 * amount * amount);
    if amount > 0.0 { 0.5 * eased } else { eased }
}

fn light_and_color(img: &mut Pixels, e: &Edits) -> Vec<Rgb> {
    let t = &e.tune;
    let auto = if e.auto_color { color_balance(img) } else { [1.0; 3] };
    let (low, high) = if e.auto_contrast { contrast_range(img, auto) } else { (0.0, 1.0) };
    let tint = t.gain();
    let scale = 1.0 / (high - low).max(0.05);
    // A stop doubles the light, which these levels hold as about the power of 1/2.2.
    let light = 2f32.powf(t.exposure / 2.2);
    // Whites and Blacks move the two ends.
    let (black, white) = (-0.2 * t.blacks, 1.0 - 0.3 * t.whites);
    let ends = 1.0 / (white - black);
    let by_tone = t.shadows != 0.0 || t.highlights != 0.0;
    let high = gentle(t.highlights);
    let w = img.w;
    let one = |p: Rgb| -> (Rgb, Rgb) {
        // Tones may pass white until Highlights has had its chance to bring them back.
        let mut v = [0, 1, 2].map(|c| (((p[c] * auto[c] - low) * scale).max(0.0) * tint[c] * light - black) * ends);
        let below = v.map(|c| c < -0.002);
        v = v.map(|c| c.max(0.0));
        if t.contrast != 0.0 { v = v.map(|c| contrast(c, t.contrast)); }
        if by_tone {
            let l = luma(v).max(1e-4);
            let new = if t.shadows > 0.0 { lift(l, t.shadows) } else { shade(l, -t.shadows) };
            let new = if high > 0.0 { raise(new, high) } else { lower(new, -high) };
            // A colour already past white stays so, or the first touch of a slider would change it.
            let most = v[0].max(v[1]).max(v[2]).max(1.0);
            v = v.map(|c| c * new / l);
            // A colour that would pass white is made paler instead, so it keeps its brightness.
            let top = v[0].max(v[1]).max(v[2]);
            if top > most {
                let pale = (most - new).max(0.0) / (top - new).max(1e-4);
                v = v.map(|c| (new + (c - new) * pale).max(0.0));
            }
        }
        let lost = [0, 1, 2].map(|c| f32::from(match e.clipping {
            Some(Clipping::Highlights) => v[c] > 1.002,
            Some(Clipping::Shadows) => below[c],
            None => false,
        }));
        v = v.map(|c| c.min(1.0));
        if t.vibrance != 0.0 || t.saturation != 0.0 {
            let l = luma(v);
            let more = (1.0 + vibrance(v, t.vibrance)) * (1.0 + t.saturation);
            v = v.map(|c| (l + (c - l) * more).clamp(0.0, 1.0));
        }
        (v, lost)
    };
    let mut lost = Vec::new();
    if e.clipping.is_some() {
        lost = vec![[0.0; 3]; img.px.len()];
        each_row(&mut lost, w, |y, row| for (out, p) in row.iter_mut().zip(&img.px[y * w..]) { *out = one(*p).1; });
    }
    each_row(&mut img.px, w, |_, row| for p in row { *p = one(*p).0; });
    lost
}

/// How much stronger Vibrance makes a colour: weak ones most, and skin less.
fn vibrance(p: Rgb, amount: f32) -> f32 {
    let (top, least) = (p[0].max(p[1]).max(p[2]), p[0].min(p[1]).min(p[2]));
    if top - least < 1e-4 { return 0.0; }
    let strong = (top - least) / top;
    if amount < 0.0 { return amount * (0.9 - 0.4 * strong); }
    // From 0 at red to 1 at yellow. Skin is in between.
    let orange = if p[0] >= p[1] && p[1] >= p[2] { (p[1] - p[2]) / (top - least) } else { 0.0 };
    1.2 * amount * (1.0 - strong) * (1.0 - 2.0 * orange * (1.0 - orange))
}

/// Makes things stand out more (above 0) or less from what is around them, within `sigma` pixels.
/// Differences well past `strong` are edges already, and are left alone so they gain no halo.
fn local_contrast(img: &mut Pixels, amount: f32, sigma: f32, strong: f32) {
    let w = img.w;
    let soft = blur(img, sigma);
    let amount = amount * if amount > 0.0 { 1.1 } else { 0.7 };
    each_row(&mut img.px, w, |y, row| {
        for (p, s) in row.iter_mut().zip(&soft.px[y * w..]) {
            let l = luma(*p);
            let d = l - luma(*s);
            // Black and white have no room to change.
            let room = (4.0 * l * (1.0 - l)).clamp(0.0, 1.0).sqrt();
            let d = amount * room * d / (1.0 + (d / strong).powi(2));
            *p = p.map(|v| (v + d).clamp(0.0, 1.0));
        }
    });
}

/// A smooth blur: three passes of a moving average, along the rows and then the columns.
fn blur(img: &Pixels, sigma: f32) -> Pixels {
    // The average's two end pixels count in part, so a radius slider has no steps.
    let reach = (((4.0 * sigma * sigma + 1.0).sqrt() - 1.0) / 2.0).max(0.0);
    let (r, part) = (reach as usize, reach.fract());
    let across = |src: &Pixels| -> Pixels {
        let mut px = src.px.clone();
        each_row(&mut px, src.w, |_, row| {
            let mut from = row.to_vec();
            let last = row.len() - 1;
            let share = 1.0 / (2.0 * reach + 1.0);
            for _ in 0..3 {
                let mut sum = from[0].map(|v| v * (r + 1) as f32);
                for i in 1..=r { let p = from[i.min(last)]; for c in 0..3 { sum[c] += p[c]; } }
                for (x, out) in row.iter_mut().enumerate() {
                    let (add, drop) = (from[(x + r + 1).min(last)], from[x.saturating_sub(r)]);
                    let before = from[x.saturating_sub(r + 1)];
                    *out = [0, 1, 2].map(|c| (sum[c] + part * (add[c] + before[c])) * share);
                    for c in 0..3 { sum[c] += add[c] - drop[c]; }
                }
                from.copy_from_slice(row);
            }
        });
        // Turned on its side, so the next pass runs along the other direction.
        let (w, h) = (src.h, src.w);
        let mut turned = vec![[0.0; 3]; w * h];
        each_row(&mut turned, w, |y, row| {
            for (x, p) in row.iter_mut().enumerate() { *p = px[x * src.w + y]; }
        });
        Pixels { w, h, px: turned }
    };
    across(&across(img))
}

/// Changes every pixel, given how far it is from the middle: 0 there and 1 in the corners.
fn by_distance(img: &mut Pixels, work: impl Fn(usize, usize, f32, &mut Rgb) + Sync) {
    by_distance_from(img, [0.5, 0.5], work);
}

/// The same from any place, from 0 to 1 across and down.
fn by_distance_from(img: &mut Pixels, from: [f32; 2], work: impl Fn(usize, usize, f32, &mut Rgb) + Sync) {
    let (w, h) = (img.w, img.h);
    each_row(&mut img.px, w, |y, row| {
        let dy = ((y as f32 + 0.5) / h as f32 - from[1]) * 2.0;
        for (x, p) in row.iter_mut().enumerate() {
            let dx = ((x as f32 + 0.5) / w as f32 - from[0]) * 2.0;
            work(x, y, ((dx * dx + dy * dy) / 2.0).sqrt(), p);
        }
    });
}

/// The same made-up noise every time, from -1 to 1, so grain doesn't flicker while a slider moves.
fn noise(x: usize, y: usize, kind: u32) -> f32 {
    let mut n = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77) ^ kind.wrapping_mul(0xC2B2_AE3D);
    n = (n ^ (n >> 15)).wrapping_mul(0x2C1B_3C6D);
    n = (n ^ (n >> 12)).wrapping_mul(0x297A_2D39);
    n ^= n >> 15;
    // Two of them together are more often near the middle, as film grain is.
    ((n & 0xFFFF) as f32 + (n >> 16) as f32) / 65535.0 - 1.0
}

/// The same, with grains `size` pixels wide.
fn grain(x: usize, y: usize, size: f32, kind: u32) -> f32 {
    let (x, y) = (x as f32 / size, y as f32 / size);
    let (fx, fy) = (x.fract(), y.fract());
    let (x, y) = (x as usize, y as usize);
    let across = |y| noise(x, y, kind) * (1.0 - fx) + noise(x + 1, y, kind) * fx;
    across(y) * (1.0 - fy) + across(y + 1) * fy
}

/// Sharpen, for a picture or a part cut from one. `short_side` is that of the whole picture.
pub fn sharpen(img: &mut Pixels, values: &Values, short_side: f32) {
    let [amount, radius, threshold, ..] = *values;
    if amount <= 0.0 { return; }
    let w = img.w;
    // Below about half a pixel there is nothing to sharpen, so small photos count as larger.
    let soft = blur(img, short_side.max(1000.0) * (0.0004 + 0.004 * radius));
    each_row(&mut img.px, w, |y, row| {
        for (p, s) in row.iter_mut().zip(&soft.px[y * w..]) {
            // The same change for all three colours, so edges don't gain a tint.
            let mut d = luma(*p) - luma(*s);
            if threshold > 0.0 {
                let limit = threshold * 0.1;
                d *= smoothstep(limit * 0.5, limit, d.abs());
            }
            let d = d * 2.4 * amount;
            *p = p.map(|v| (v + d).clamp(0.0, 1.0));
        }
    });
}

/// `values` are those of the effect's `controls`. Sizes follow the picture, so they look the same
/// on a small copy. `focus` is the spot that stays sharp.
fn apply_effect(img: &mut Pixels, effect: Effect, values: &Values, focus: [f32; 2]) {
    let w = img.w;
    let short = img.short_side();
    match effect {
        Effect::Sharpen => sharpen(img, values, short),
        Effect::SoftFocus => {
            let [strength, radius, sharp, ..] = *values;
            let soft = blur(img, short * (0.002 + 0.02 * radius));
            by_distance_from(img, focus, |x, y, d, p| {
                let far = smoothstep(sharp * 1.3 - 0.45, sharp * 1.3, d);
                *p = mix(*p, soft.px[y * w + x], strength * far);
            });
        }
        Effect::Glow => {
            let [strength, radius, threshold, ..] = *values;
            let mut light = img.clone();
            by_distance(&mut light, |_, _, _, p| {
                let from = threshold * 0.8;
                let k = if threshold > 0.0 { smoothstep(from, from + 0.2, luma(*p)) } else { 1.0 };
                *p = p.map(|v| v * k);
            });
            let soft = blur(&light, short * (0.004 + 0.035 * radius));
            by_distance(img, |x, y, _, p| {
                let s = soft.px[y * w + x].map(|v| v * v * strength * 0.8);
                *p = [0, 1, 2].map(|c| 1.0 - (1.0 - p[c]) * (1.0 - s[c]));
            });
        }
        Effect::Dramatic => {
            let [strength, radius, color, ..] = *values;
            let soft = blur(img, short * (0.006 + 0.05 * radius));
            by_distance(img, |x, y, _, p| {
                let (l, around) = (luma(*p), luma(soft.px[y * w + x]));
                // More detail, with the large bright and dark areas brought together.
                let new = (l + strength * (1.8 * (l - around) + 0.45 * (0.5 - around))).clamp(0.0, 1.0);
                let k = new / l.max(0.02);
                *p = p.map(|v| (new + (v * k - l * k) * (1.0 + 0.8 * color)).clamp(0.0, 1.0));
            });
        }
        Effect::Infrared => {
            let [foliage, glow, steep, ..] = *values;
            // Leaves shine in infrared and blue sky is dark. The three add up to 1, so greys stay.
            let share = [0.5, 0.5 + 1.1 * foliage, -1.1 * foliage];
            by_distance(img, |_, _, _, p| {
                let v = (0..3).map(|c| p[c] * share[c]).sum::<f32>().clamp(0.0, 1.0);
                *p = [contrast(v, steep); 3];
            });
            let soft = blur(img, short * 0.02);
            by_distance(img, |x, y, _, p| {
                let s = soft.px[y * w + x][0].powi(2) * glow * 0.7;
                *p = p.map(|v| 1.0 - (1.0 - v) * (1.0 - s));
            });
        }
        Effect::CrossProcess => {
            let [strength, tone, ..] = *values;
            by_distance(img, |_, _, _, p| {
                let new = [
                    contrast(p[0], 0.8),
                    contrast(p[1], 0.45) * (1.0 - 0.12 * tone.max(0.0)) + 0.06 * (-tone).max(0.0) * p[1],
                    0.16 + 0.12 * tone + (0.66 - 0.08 * tone.abs()) * p[2],
                ];
                *p = mix(*p, new.map(|v| v.clamp(0.0, 1.0)), strength);
            });
        }
        Effect::Faded => {
            let [strength, tint, ..] = *values;
            let paper = [0.2 + 0.05 * tint, 0.19, 0.19 - 0.06 * tint];
            by_distance(img, |_, _, _, p| {
                let l = luma(*p);
                let new = [0, 1, 2].map(|c| (l + (p[c] - l) * 0.6) * 0.72 + paper[c]);
                *p = mix(*p, new.map(|v| v.min(1.0)), strength);
            });
        }
        Effect::TwoTone => {
            let [dark, light, steep, strength, ..] = *values;
            let (dark, light) = (hue_color(dark, 0.8, 0.3), hue_color(light, 0.4, 1.0));
            by_distance(img, |_, _, _, p| *p = mix(*p, mix(dark, light, contrast(luma(*p), steep)), strength));
        }
        Effect::Negative => {
            let [strength, base, ..] = *values;
            // Film's orange base lets through less green, and less blue still.
            let gain = [1.0, 1.0 + 0.6 * base, 1.0 + 1.3 * base];
            by_distance(img, |_, _, _, p| {
                let new = [0, 1, 2].map(|c| 1.0 - (p[c] * gain[c]).min(1.0));
                *p = mix(*p, new, strength);
            });
        }
        Effect::Posterize => {
            let [levels, smooth, strength, ..] = *values;
            let steps = 1.0 + (levels * 9.0).round();
            let soft = blur(img, short * 0.008 * smooth);
            by_distance(img, |x, y, _, p| {
                let new = soft.px[y * w + x].map(|v| (v * steps).round() / steps);
                *p = mix(*p, new, strength);
            });
        }
        Effect::Pixelate => {
            let [size, strength, ..] = *values;
            let size = ((short * (0.006 + 0.09 * size)).round() as usize).max(2);
            let across = w.div_ceil(size);
            let mut sums = vec![([0.0f32; 3], 0.0f32); across * img.h.div_ceil(size)];
            for (i, p) in img.px.iter().enumerate() {
                let square = &mut sums[i / w / size * across + i % w / size];
                for c in 0..3 { square.0[c] += p[c]; }
                square.1 += 1.0;
            }
            by_distance(img, |x, y, _, p| {
                let (sum, count) = sums[y / size * across + x / size];
                *p = mix(*p, sum.map(|v| (v / count).min(1.0)), strength);
            });
        }
        Effect::ZoomBlur => {
            let [strength, sharp, ..] = *values;
            const STEPS: usize = 24;
            let from = img.clone();
            let (cx, cy) = (focus[0] * w as f32, focus[1] * img.h as f32);
            by_distance_from(img, focus, |x, y, d, p| {
                let reach = 0.3 * strength * smoothstep(sharp * 0.8, sharp * 0.8 + 0.5, d);
                if reach <= 0.0 { return; }
                let (x, y) = (x as f32 + 0.5, y as f32 + 0.5);
                // A little unevenness hides the separate steps.
                let start = noise(x as usize, y as usize, 9) * 0.5 + 0.5;
                let mut sum = [0.0; 3];
                for i in 0..STEPS {
                    let t = 1.0 - reach * (i as f32 + start) / STEPS as f32;
                    let q = from.sample(cx + (x - cx) * t, cy + (y - cy) * t);
                    for c in 0..3 { sum[c] += q[c]; }
                }
                *p = sum.map(|v| (v / STEPS as f32).clamp(0.0, 1.0));
            });
        }
        Effect::Sketch => {
            let [wide, dark, color, ..] = *values;
            let soft = blur(img, short.max(300.0) * (0.0015 + 0.02 * wide));
            by_distance(img, |x, y, _, p| {
                let l = luma(*p);
                // Paper wherever a place is as light as its surroundings, and a line where darker.
                let line = ((l + 0.02) / (luma(soft.px[y * w + x]) + 0.02)).min(1.0).powf(1.0 + 9.0 * dark);
                let tint = p.map(|v| 1.0 - (1.0 - (v / l.max(0.05)).min(1.6) * 0.62).clamp(0.0, 1.0) * color);
                *p = tint.map(|t| (line * t).clamp(0.0, 1.0));
            });
        }
        Effect::Halftone => {
            let [size, color, strength, ..] = *values;
            let cell = 2.5 + short * (0.003 + 0.03 * size);
            let soft = blur(img, cell * 0.35);
            let turn = std::f32::consts::FRAC_1_SQRT_2;
            by_distance(img, |x, y, _, p| {
                // Rows of dots on the slant, as in a newspaper. A dot is as large as its place is dark.
                let (x, y) = (x as f32 + 0.5, y as f32 + 0.5);
                let (u, v) = ((x + y) * turn / cell, (y - x) * turn / cell);
                let (mu, mv) = (u.floor() + 0.5, v.floor() + 0.5);
                let at = soft.sample((mu - mv) * turn * cell, (mu + mv) * turn * cell);
                let l = luma(at);
                // The dot covers as much of its square as the place is dark, and all of it when black.
                let dark = (1.0 - l).clamp(0.0, 1.0);
                let radius = (dark / std::f32::consts::PI).sqrt() * (1.0 + 0.26 * dark.powi(4));
                let away = ((u - mu).powi(2) + (v - mv).powi(2)).sqrt();
                let ink = ((radius - away) * cell + 0.5).clamp(0.0, 1.0);
                let ink_color = at.map(|c| (c / l.max(0.05) * 0.45).min(1.0) * color);
                *p = mix(*p, mix([0.98, 0.975, 0.96], ink_color, ink), strength);
            });
        }
        // The panel moves Temperature instead (see `WARM`), so this is no longer chosen there.
        Effect::Warm => {
            let [k, tint, ..] = *values;
            let gain = [1.0 + 0.16 * k + 0.05 * tint, 1.0 + 0.04 * k - 0.1 * tint, 1.0 - 0.18 * k + 0.05 * tint];
            by_distance(img, |_, _, _, p| *p = [0, 1, 2].map(|c| (p[c] * gain[c]).min(1.0)));
        }
        Effect::BlackWhite => {
            let [reds, greens, blues, contrast, strength] = *values;
            // They always add up to 1, so greys stay as they are whatever the colours do.
            let share = [0.299 * 8f32.powf(reds), 0.587 * 8f32.powf(greens), 0.114 * 8f32.powf(blues)];
            let all: f32 = share.iter().sum();
            let steep = 1.0 + contrast * if contrast > 0.0 { 1.2 } else { 0.7 };
            by_distance(img, |_, _, _, p| {
                let grey = (0..3).map(|c| p[c] * share[c]).sum::<f32>() / all;
                *p = mix(*p, [(0.5 + (grey - 0.5) * steep).clamp(0.0, 1.0); 3], strength);
            });
        }
        Effect::Sepia => {
            let [strength, tone, fade, ..] = *values;
            by_distance(img, |_, _, _, p| {
                let l = luma(*p);
                let toned = [l.powf(0.82), l.powf(1.0 - 0.15 * tone) * (0.96 + 0.04 * tone), l.powf(1.28) * (0.86 - 0.12 * tone.max(0.0))];
                let toned = toned.map(|v| v * (1.0 - 0.3 * fade) + 0.2 * fade);
                *p = mix(*p, toned, strength);
            });
        }
        Effect::ToyCamera => {
            let [edges, corners, punch, film, color] = *values;
            let soft = blur(img, short * (0.002 + 0.014 * edges));
            let size = (short / 900.0).max(1.0) * 1.6;
            by_distance(img, |x, y, d, p| {
                let far = if edges > 0.0 { smoothstep(0.2, 0.75, d) } else { 0.0 };
                let q = mix(*p, soft.px[y * w + x], far);
                let q = mix([luma(q); 3], q, color).map(|v| contrast(v.clamp(0.0, 1.0), 0.6 * punch));
                let light = 1.0 - 0.95 * corners * smoothstep(0.35, 1.05, d);
                let l = luma(q);
                let n = grain(x, y, size, 20) * 0.3 * film * (0.35 + 2.6 * l * (1.0 - l)).min(1.0);
                *p = q.map(|v| ((v + n) * light).clamp(0.0, 1.0));
            });
        }
        Effect::Vignette => {
            let [strength, size, softness, ..] = *values;
            let from = 0.1 + 0.7 * size;
            let to = from + 0.05 + 0.9 * softness;
            by_distance(img, |_, _, d, p| {
                let k = 0.9 * strength.abs() * smoothstep(from, to, d);
                *p = mix(*p, [if strength < 0.0 { 1.0 } else { 0.0 }; 3], k);
            });
        }
        Effect::Grain => {
            let [strength, size, color, ..] = *values;
            let size = (short / 900.0).max(1.0) * (1.0 + 3.0 * size);
            by_distance(img, |x, y, _, p| {
                // Least in the brightest and darkest parts.
                let l = luma(*p);
                let k = 0.35 * strength * (0.35 + 2.6 * l * (1.0 - l)).min(1.0);
                let grey = grain(x, y, size, 0);
                for (c, v) in p.iter_mut().enumerate() {
                    let n = if color > 0.0 { grey + (grain(x, y, size, c as u32 + 1) - grey) * color } else { grey };
                    *v = (*v + n * k).clamp(0.0, 1.0);
                }
            });
        }
    }
}

/// The square around a spot, kept inside the picture: left, top, right, bottom.
fn around(img: &Pixels, x: f32, y: f32, r: f32) -> [usize; 4] {
    let end = |v: f32, max: usize| (v.ceil().max(0.0) as usize).min(max);
    let start = |v: f32| v.floor().max(0.0) as usize;
    [start(x - r).min(img.w), start(y - r).min(img.h), end(x + r + 1.0, img.w), end(y + r + 1.0, img.h)]
}

fn place(img: &Pixels, fix: &Fix) -> (f32, f32, f32) {
    let r = (fix.radius * img.w.max(img.h) as f32).max(3.0);
    (fix.at[0] * img.w as f32, fix.at[1] * img.h as f32, r)
}

/// Turns strong red inside the circle to a neutral dark tone. Skin is redder than grey but far less
/// red than a flash in the eye, so it stays.
fn fix_red_eye(img: &mut Pixels, fix: &Fix) {
    let (cx, cy, r) = place(img, fix);
    let [x0, y0, x1, y1] = around(img, cx, cy, r);
    for y in y0..y1 {
        for x in x0..x1 {
            let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt() / r;
            let p = &mut img.px[y * img.w + x];
            let red = p[0] / p[1].max(p[2]).max(0.02);
            let amount = smoothstep(1.55, 2.1, red) * smoothstep(0.12, 0.25, p[0]) * (1.0 - smoothstep(0.85, 1.0, d));
            let grey = (p[1] + p[2]) / 2.0 * 0.9;
            *p = mix(*p, [grey; 3], amount);
        }
    }
}

const RING: usize = 28;

/// Covers a spot with a nearby patch, shifted in colour to meet the edge all the way round.
fn retouch(img: &mut Pixels, fix: &Fix) {
    let (cx, cy, r) = place(img, fix);
    let ring: [[f32; 2]; RING] = std::array::from_fn(|i| {
        let (s, c) = (i as f32 / RING as f32 * std::f32::consts::TAU).sin_cos();
        [c * r * 1.15, s * r * 1.15]
    });
    // Averaged a little, so noise in one pixel doesn't leave a streak.
    let at = |x: f32, y: f32| -> Rgb {
        let mut sum = [0.0; 3];
        for (dx, dy) in [(0.0, 0.0), (-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)] {
            let p = img.sample(x + dx, y + dy);
            for c in 0..3 { sum[c] += p[c] / 5.0; }
        }
        sum
    };
    let differ = |a: Rgb, b: Rgb| (0..3).map(|c| (a[c] - b[c]).powi(2)).sum::<f32>();
    let edge = ring.map(|[x, y]| at(cx + x, cy + y));

    // The best patch looks like the spot's surroundings, and has no blemish of its own.
    let mut best: Option<(f32, f32, f32)> = None;
    for far in [2.4, 3.2, 4.2] {
        for i in 0..16 {
            let (s, c) = (i as f32 / 16.0 * std::f32::consts::TAU).sin_cos();
            let (ox, oy) = (c * r * far, s * r * far);
            let reach = r * 1.2;
            let (sx, sy) = (cx + ox, cy + oy);
            if sx < reach || sy < reach || sx + reach > img.w as f32 || sy + reach > img.h as f32 {
                continue;
            }
            let there = ring.map(|[x, y]| at(sx + x, sy + y));
            let mean = [0, 1, 2].map(|c| there.iter().map(|p| p[c]).sum::<f32>() / RING as f32);
            let match_edge: f32 = there.iter().zip(&edge).map(|(a, b)| differ(*a, *b)).sum();
            let plain: f32 = ring.iter().flat_map(|[x, y]| [0.25, 0.6].map(|k| (x * k, y * k)))
                .map(|(x, y)| differ(at(sx + x, sy + y), mean)).sum();
            let cost = (match_edge + plain * 0.5) * (1.0 + far * 0.05);
            if best.is_none_or(|b| cost < b.0) { best = Some((cost, ox, oy)); }
        }
    }
    let Some((_, ox, oy)) = best else { return };
    let shift: [Rgb; RING] = std::array::from_fn(|i| {
        let there = at(cx + ox + ring[i][0], cy + oy + ring[i][1]);
        [0, 1, 2].map(|c| edge[i][c] - there[c])
    });
    let [x0, y0, x1, y1] = around(img, cx, cy, r);
    let mut patch = Vec::new();
    for y in y0..y1 {
        for x in x0..x1 {
            let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
            let d = (dx * dx + dy * dy).sqrt() / r;
            if d >= 1.0 { continue; }
            let (mut sum, mut weight) = ([0.0; 3], 0.0);
            for (point, s) in ring.iter().zip(&shift) {
                let k = 1.0 / ((point[0] - dx).powi(2) + (point[1] - dy).powi(2)).max(1.0);
                for c in 0..3 { sum[c] += s[c] * k; }
                weight += k;
            }
            let from = img.sample(x as f32 + 0.5 + ox, y as f32 + 0.5 + oy);
            let new = [0, 1, 2].map(|c| (from[c] + sum[c] / weight).clamp(0.0, 1.0));
            let i = y * img.w + x;
            patch.push((i, mix(new, img.px[i], smoothstep(0.75, 1.0, d))));
        }
    }
    for (i, p) in patch { img.px[i] = p; }
}

/// Where the parts of a framed picture go, in pixels.
struct Layout {
    w: usize,
    h: usize,
    /// The top left corner of the photo.
    left: usize,
    top: usize,
    /// How far the part beside the photo reaches: the inner band, the mat or the thin line.
    band: usize,
    /// The narrowest side, before the picture is given the shape of a print.
    side: usize,
}

/// How large the letters on a Showcase frame are, for a photo whose longest side is `long`.
pub fn showcase_letters(size: f32, long: f32) -> f32 {
    long * (0.012 + 0.03 * size)
}

fn layout(w: usize, h: usize, frame: &Frame) -> Layout {
    let short = w.min(h) as f32;
    let long = w.max(h) as f32;
    let part = |v: f32| v.round().max(1.0) as usize;
    let mut band = part((0.01 + 0.13 * frame.width) * short);
    let mut side = band;
    let (mut above, mut below) = (side, side);
    match frame.style {
        FrameStyle::Border => {
            if frame.outer_width > 0.0 { side += part(0.13 * frame.outer_width * short); }
            (above, below) = (side, side);
        }
        FrameStyle::Mat => {}
        FrameStyle::Instant => below = side * 7 / 2,
        FrameStyle::Showcase => {
            band = if frame.outer_width > 0.0 { part(0.008 * frame.outer_width * long) } else { 0 };
            side = band + part((0.01 + 0.1 * frame.width) * long);
            // Two lines of text take up 3 letter heights. A second line gets one more, so it stays
            // clear of the edge. There is as much room above, which keeps the photo in the middle.
            let room = if frame.has_two_lines() { 4.0 } else { 3.0 };
            above = side.max(band + part(room * showcase_letters(frame.caption.size, long)));
            below = above;
        }
    }
    let (mut left, mut top) = (side, above);
    let (mut all_w, mut all_h) = (w + side * 2, h + above + below);
    if let Some([a, b]) = frame.size {
        // The print stands or lies like the photo, unless it is turned.
        let ratio = if (w >= h) != frame.turned { a.max(b) / a.min(b) } else { a.min(b) / a.max(b) };
        let (wide, high) = (part(all_h as f32 * ratio), part(all_w as f32 / ratio));
        if wide > all_w {
            left += (wide - all_w) / 2;
            all_w = wide;
        } else if high > all_h {
            top += (high - all_h) * above / (above + below);
            all_h = high;
        }
    }
    Layout { w: all_w, h: all_h, left, top, band, side }
}

/// How large a picture of this size is with its frame.
pub fn framed_size(w: usize, h: usize, frame: &Frame) -> (usize, usize) {
    let l = layout(w, h, frame);
    (l.w, l.h)
}

/// Returns the framed picture, and where the photo sits in it, from 0 to 1.
fn add_frame(img: Pixels, frame: &Frame) -> (Pixels, [f32; 4]) {
    let Layout { w, h, left, top, band, side } = layout(img.w, img.h, frame);
    let float = |c: [u8; 3]| c.map(|v| f32::from(v) / 255.0);
    let (color, outer) = (float(frame.color), float(frame.outer_color));
    let two_bands = frame.style == FrameStyle::Border && frame.outer_width > 0.0;
    let mut px = vec![if two_bands { outer } else { color }; w * h];
    let edge = side / 4;
    let cut = (side / 30).max(1);
    // Fills the part of a row that is within `by` of the photo.
    let beside = |y: usize, row: &mut [Rgb], by: usize, color: Rgb| {
        if y + by >= top && y < top + img.h + by { row[left - by..left + img.w + by].fill(color); }
    };
    let (mid_x, mid_y) = (w as f32 / 2.0, h as f32 / 2.0);
    let reach = 0.454 * mid_x.hypot(mid_y);
    each_row(&mut px, w, |y, row| {
        match frame.style {
            FrameStyle::Border => if two_bands { beside(y, row, band, color) },
            FrameStyle::Mat => if y >= edge && y < h - edge {
                row[edge..w - edge].fill([0.97, 0.965, 0.945]);
                // A thin line where the mat was cut.
                beside(y, row, cut, [0.72, 0.71, 0.69]);
            },
            FrameStyle::Instant => {}
            FrameStyle::Showcase => {
                let dy = (y as f32 + 0.5 - mid_y) / reach;
                for (x, p) in row.iter_mut().enumerate() {
                    let dx = (x as f32 + 0.5 - mid_x) / reach;
                    let light = 0.8 * frame.glow * (-(dx * dx + dy * dy)).exp();
                    // A little grain, or the soft light would show as rings.
                    let n = ((x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77)).wrapping_mul(0xC2B2_AE3D);
                    let n = (n ^ (n >> 15)).wrapping_mul(0x27D4_EB2F);
                    let grain = ((n >> 16) as f32 / 65535.0 - 0.5) * 2.5 / 255.0;
                    *p = color.map(|c| (c + (1.0 - c) * light + grain).clamp(0.0, 1.0));
                }
                beside(y, row, band, outer);
            }
        }
        if y >= top && y < top + img.h {
            let from = (y - top) * img.w;
            row[left..left + img.w].copy_from_slice(&img.px[from..from + img.w]);
        }
    });
    let (fw, fh) = (w as f32, h as f32);
    let inner = [left as f32 / fw, top as f32 / fh, (left + img.w) as f32 / fw, (top + img.h) as f32 / fh];
    (Pixels { w, h, px }, inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(w: usize, h: usize, f: impl Fn(f32, f32) -> Rgb) -> Pixels {
        let px = (0..h).flat_map(|y| (0..w).map(move |x| (x, y)))
            .map(|(x, y)| f(x as f32 / w as f32, y as f32 / h as f32)).collect();
        Pixels { w, h, px }
    }

    fn frame(style: FrameStyle, width: f32, color: [u8; 3]) -> Frame {
        Frame { style, width, color, ..Default::default() }
    }

    fn scene() -> Pixels {
        picture(300, 200, |x, y| [0.2 + 0.6 * x, 0.25 + 0.5 * y, 0.6 - 0.4 * x * y])
    }

    fn mean(p: &Pixels) -> Rgb {
        [0, 1, 2].map(|c| p.px.iter().map(|v| v[c]).sum::<f32>() / p.px.len() as f32)
    }

    fn edited(src: &Pixels, change: impl Fn(&mut Edits)) -> Pixels {
        let mut e = Edits::default();
        change(&mut e);
        assert!(!e.is_none());
        render(src, &e).pixels
    }

    #[test]
    fn one_line_gives_the_angle_the_slider_would_need() {
        let src = scene();
        let size = (src.w, src.h);
        for line in [[[0.2, 0.5], [0.8, 0.56]], [[0.8, 0.45], [0.2, 0.5]], [[0.5, 0.1], [0.54, 0.9]], [[0.46, 0.9], [0.5, 0.1]]] {
            let lined = Edits { lines: vec![line], ..Default::default() };
            let angle = lined.angle(size);
            assert!(angle.abs() > 1.0 && angle.abs() < 15.0, "{angle}");
            let turned = Edits { straighten: angle, ..Default::default() };
            assert_eq!(turned.angle(size), angle);
            for at in [[0.5, 0.5], [0.2, 0.3], [0.9, 0.8]] {
                let (a, b) = (lined.to_original(at, size), turned.to_original(at, size));
                assert!((a[0] - b[0]).abs() < 0.01 && (a[1] - b[1]).abs() < 0.01, "{a:?} {b:?}");
            }
        }
    }

    #[test]
    fn no_edits_change_nothing_and_every_edit_changes_something() {
        let src = scene();
        assert_eq!(render(&src, &Edits::default()).pixels.px, src.px);
        for (i, effect) in Effect::ALL.iter().enumerate() {
            assert_eq!(effect.index(), i);
            let out = edited(&src, |e| e.effects[i] = Some(Effect::ALL[i].start()));
            assert_eq!((out.w, out.h), (300, 200));
            assert!(out.px != src.px, "{}", Effect::ALL[i].label());
        }
    }

    /// Colourful, with fine detail for the effects that work on it.
    fn busy() -> Pixels {
        picture(300, 200, |x, y| {
            let fine = 0.06 * (x * 400.0).sin() * (y * 300.0).cos();
            [0.2 + 0.6 * x + fine, 0.25 + 0.5 * y + fine, 0.7 - 0.5 * x * y + fine]
        })
    }

    #[test]
    fn every_control_of_every_effect_does_something_and_stays_in_range() {
        let src = busy();
        for (i, effect) in Effect::ALL.iter().enumerate() {
            assert!(effect.controls().len() >= 2 && effect.controls().len() <= MOST_CONTROLS);
            let start = edited(&src, |e| e.effects[i] = Some(effect.start()));
            for (n, control) in effect.controls().iter().enumerate() {
                assert!((control.least..=1.0).contains(&control.start));
                for v in [control.least, 1.0] {
                    let mut values = effect.start();
                    values[n] = v;
                    let out = edited(&src, |e| e.effects[i] = Some(values));
                    assert!(out.px.iter().flatten().all(|v| v.is_finite() && (0.0..=1.0).contains(v)), "{} {}", effect.label(), control.label);
                    if v != control.start { assert!(out.px != start.px, "{} {} at {v}", effect.label(), control.label); }
                }
            }
        }
    }

    #[test]
    fn effect_controls_move_the_right_way() {
        let with = |src: &Pixels, effect: Effect, set: &[(usize, f32)]| edited(src, |e| {
            let mut values = effect.start();
            for (n, v) in set { values[*n] = *v; }
            e.effects[effect.index()] = Some(values);
        });
        // Black and white: each colour's slider changes that colour, and greys stay put.
        for c in 0..3 {
            let mut color = [0.2; 3];
            color[c] = 0.7;
            let src = picture(8, 8, |_, _| color);
            let at = |v| with(&src, Effect::BlackWhite, &[(c, v)]).px[0][0];
            assert!(at(-1.0) < at(0.0) - 0.02 && at(1.0) > at(0.0) + 0.05, "{c}");
            let grey = picture(8, 8, |_, _| [0.4; 3]);
            assert!((with(&grey, Effect::BlackWhite, &[(c, 1.0)]).px[0][0] - 0.4).abs() < 1e-4);
        }
        // Vignette: the corner darkens one way and lightens the other. The middle never changes.
        let plain = picture(100, 100, |_, _| [0.5; 3]);
        let (light, dark) = (with(&plain, Effect::Vignette, &[(0, -1.0)]), with(&plain, Effect::Vignette, &[(0, 1.0)]));
        assert!(light.px[0][0] > 0.7 && dark.px[0][0] < 0.3);
        assert_eq!((light.px[50 * 100 + 50], dark.px[50 * 100 + 50]), ([0.5; 3], [0.5; 3]));
        // Sharpen: a high threshold leaves faint detail alone.
        let faint = picture(100, 100, |x, _| [if (x * 100.0) as usize % 8 < 4 { 0.5 } else { 0.51 }; 3]);
        let change = |p: &Pixels| p.px.iter().zip(&faint.px).map(|(a, b)| (a[0] - b[0]).abs()).fold(0.0, f32::max);
        assert!(change(&with(&faint, Effect::Sharpen, &[])) > 0.002);
        assert_eq!(change(&with(&faint, Effect::Sharpen, &[(2, 1.0)])), 0.0);
        // Soft Focus: the middle stays sharp until the sharp area is 0.
        let src = busy();
        let mid = 100 * 300 + 150;
        assert_eq!(with(&src, Effect::SoftFocus, &[]).px[mid], src.px[mid]);
        assert!(with(&src, Effect::SoftFocus, &[(2, 0.0)]).px[mid + 1] != src.px[mid + 1]);
    }

    #[test]
    fn color_and_art_effects_do_what_their_names_say() {
        let with = |src: &Pixels, effect: Effect, set: &[(usize, f32)]| edited(src, |e| {
            let mut values = effect.start();
            for (n, v) in set { values[*n] = *v; }
            e.effects[effect.index()] = Some(values);
        });
        let flat = |c: Rgb| picture(60, 60, |_, _| c);
        let one = |c: Rgb, effect: Effect, set: &[(usize, f32)]| with(&flat(c), effect, set).px[60 * 30 + 30];
        // Infrared: leaves turn light and sky dark.
        let (leaf, sky) = (one([0.25, 0.45, 0.15], Effect::Infrared, &[]), one([0.35, 0.5, 0.85], Effect::Infrared, &[]));
        assert!(leaf[0] > 0.55 && sky[0] < 0.3, "{leaf:?} {sky:?}");
        // Negative: twice is the photo again.
        let once = one([0.2, 0.5, 0.9], Effect::Negative, &[]);
        assert!(one(once, Effect::Negative, &[]).iter().zip([0.2, 0.5, 0.9]).all(|(a, b)| (a - b).abs() < 1e-4));
        // Two-Tone: dark parts take the first colour and light parts the second.
        let red_green = [(0, 0.0), (1, 1.0 / 3.0)];
        let (dark, light) = (one([0.05; 3], Effect::TwoTone, &red_green), one([0.95; 3], Effect::TwoTone, &red_green));
        assert!(dark[0] > dark[1] * 2.0 && light[1] > light[0] * 1.3, "{dark:?} {light:?}");
        assert_eq!(hue_color(0.0, 1.0, 1.0), [1.0, 0.0, 0.0]);
        // Posterize leaves few tones, and Pixelate makes each square one colour.
        let src = busy();
        let mut tones: Vec<i32> = with(&src, Effect::Posterize, &[(0, 0.0)]).px.iter().map(|p| (p[0] * 1000.0) as i32).collect();
        tones.sort_unstable();
        tones.dedup();
        assert_eq!(tones, [0, 1000]);
        let squares = with(&src, Effect::Pixelate, &[]);
        assert!(squares.px[0] == squares.px[1] && squares.px[0] == squares.px[300] && squares.px[0] != squares.px[60]);
        // Toy Camera: black and white until Color goes up, dark in the corners, and soft only away from the middle.
        let plain = |set: &[(usize, f32)]| with(&flat([0.7, 0.5, 0.3]), Effect::ToyCamera, set).px;
        let toy = plain(&[(3, 0.0)]);
        assert!(toy.iter().all(|p| (p[0] - p[1]).abs() < 1e-4 && (p[1] - p[2]).abs() < 1e-4));
        assert!(toy[0][0] < toy[60 * 30 + 30][0] * 0.6);
        assert!(plain(&[(4, 1.0)])[60 * 30 + 30][0] > plain(&[(4, 1.0)])[60 * 30 + 30][2] + 0.2);
        let lines = picture(300, 300, |x, _| [if (x * 300.0) as usize % 4 < 2 { 0.4 } else { 0.6 }; 3]);
        let bare = with(&lines, Effect::ToyCamera, &[(1, 0.0), (2, 0.0), (3, 0.0)]);
        let step = |at: usize| (bare.px[at][0] - bare.px[at + 2][0]).abs();
        assert!(step(150 * 300 + 150) > 0.19 && step(4 * 300 + 4) < 0.05, "{} {}", step(150 * 300 + 150), step(4 * 300 + 4));
        // Pencil: an even area is blank paper, and an edge is drawn.
        assert!(one([0.3; 3], Effect::Sketch, &[])[0] > 0.98);
        let edge = with(&picture(200, 200, |x, _| [if x < 0.5 { 0.2 } else { 0.8 }; 3]), Effect::Sketch, &[]);
        assert!(edge.px[100 * 200 + 98][0] < 0.5);
        // Halftone: as dark on average as the photo, near enough.
        for tone in [0.3, 0.7] {
            let printed = luma(mean(&with(&picture(300, 300, |_, _| [tone; 3]), Effect::Halftone, &[])));
            assert!((printed - tone).abs() < 0.16, "{tone} {printed}");
        }
    }

    #[test]
    fn a_wider_blur_is_always_smoother_and_keeps_the_brightness() {
        let src = picture(200, 40, |x, _| [if x < 0.5 { 0.0 } else { 1.0 }; 3]);
        let mut before = 1.0;
        for step in 1..60 {
            let out = blur(&src, step as f32 * 0.1);
            let edge = out.px[20 * 200 + 100][0] - out.px[20 * 200 + 99][0];
            assert!(edge < before, "{step}: {edge} {before}");
            assert!((mean(&out)[0] - 0.5).abs() < 0.002, "{step}");
            before = edge;
        }
    }

    #[test]
    fn the_histogram_follows_the_photo_and_leaves_out_the_frame() {
        let src = picture(100, 100, |x, _| if x < 0.25 { [0.0, 0.5, 1.0] } else { [1.0, 0.5, 1.0] });
        let Histogram(bars) = render(&src, &Edits::default()).histogram;
        assert!((bars[0][0] - 0.25).abs() < 1e-3 && (bars[0][HISTOGRAM_BARS - 1] - 0.75).abs() < 1e-3);
        assert!((bars[1][HISTOGRAM_BARS / 2] - 1.0).abs() < 1e-3);
        let frame = Some(frame(FrameStyle::Border, 1.0, [90, 90, 90]));
        assert_eq!(render(&src, &Edits { frame, ..Default::default() }).histogram, Histogram(bars));
        let middle = |h: Histogram| (0..HISTOGRAM_BARS).map(|i| i as f32 * h.0[1][i]).sum::<f32>();
        let lighter = render(&scene(), &Edits { tune: Tuning { shadows: 0.8, ..Default::default() }, ..Default::default() }).histogram;
        assert!(middle(lighter) > middle(Histogram::of(&scene())) + 2.0);
    }

    #[test]
    fn light_and_color_move_the_right_way() {
        let src = scene();
        let l = |p: &Pixels| luma(mean(p));
        for (up, name) in [
            (|e: &mut Edits, v: f32| e.tune.highlights = v, "highlights"),
            (|e: &mut Edits, v: f32| e.tune.exposure = v, "exposure"),
            (|e: &mut Edits, v: f32| e.tune.whites = v, "whites"),
            (|e: &mut Edits, v: f32| e.tune.blacks = v, "blacks"),
        ] as [(fn(&mut Edits, f32), &str); 4] {
            // Highlights touches only the light tones, and gently.
            let (all, least) = if name == "highlights" { (1.0, 0.01) } else { (0.8, 0.03) };
            assert!(l(&edited(&src, |e| up(e, all))) > l(&src) + least, "{name}");
            assert!(l(&edited(&src, |e| up(e, -all))) < l(&src) - least, "{name}");
        }
        // Only part of this scene is dark.
        println!("shadows: {} {} {}", l(&edited(&src, |e| e.tune.shadows = -0.8)), l(&src), l(&edited(&src, |e| e.tune.shadows = 0.8)));
        assert!(l(&edited(&src, |e| e.tune.shadows = -0.8)) < l(&src) - 0.01);
        assert!(l(&edited(&src, |e| e.tune.shadows = 0.8)) > l(&src) + 0.01);
        // Shadows changes dark tones, hardly a middle gray, and nothing lighter, even at its ends.
        let tone = |v: f32, s: f32| edited(&picture(4, 4, |_, _| [v; 3]), |e| e.tune.shadows = s).px[0][0];
        assert!(tone(0.15, 0.5) > 0.23 && tone(0.15, 1.0) > 0.3);
        assert!(tone(0.15, -0.5) < 0.1 && tone(0.15, -1.0) < 0.05);
        for s in [-1.0, 1.0] {
            assert!((tone(0.5, s) - 0.5).abs() < 0.02, "{s}: {}", tone(0.5, s));
            for v in [0.6, 0.75, 0.9] { assert!((tone(v, s) - v).abs() < 1e-3, "{v} at {s}: {}", tone(v, s)); }
        }
        // Highlights down darkens light tones and leaves dark ones.
        let tone = |v: f32| edited(&picture(4, 4, |_, _| [v; 3]), |e| e.tune.highlights = -1.0).px[0][0];
        assert!(tone(0.9) < 0.75 && (tone(0.3) - 0.3).abs() < 1e-3);
        let (warm, cool) = (edited(&src, |e| e.tune.temperature = 0.8), edited(&src, |e| e.tune.temperature = -0.8));
        assert!(mean(&warm)[0] > mean(&src)[0] && mean(&warm)[2] < mean(&src)[2]);
        assert!(mean(&cool)[0] < mean(&src)[0] && mean(&cool)[2] > mean(&src)[2]);
        for p in &edited(&src, |e| e.tune.saturation = -1.0).px {
            assert!((p[0] - p[1]).abs() < 1e-4 && (p[1] - p[2]).abs() < 1e-4);
        }
        // The order of the tones is kept, so nothing looks reversed.
        for amount in [0.3, 1.0] {
            let tones: Vec<f32> = (0..=100).map(|i| i as f32 / 100.0).collect();
            for change in [lift, lower, shade, raise, contrast, |v: f32, a: f32| contrast(v, -a)] {
                let tones = tones.iter().map(|t| change(*t, amount)).collect::<Vec<_>>();
                assert!(tones.windows(2).all(|t| t[1] > t[0]), "{amount}");
            }
        }
    }

    #[test]
    fn exposure_counts_in_stops_and_the_ends_move_with_whites_and_blacks() {
        let tone = |v: f32, change: &dyn Fn(&mut Tuning)| edited(&picture(4, 4, |_, _| [v; 3]), |e| change(&mut e.tune)).px[0][0];
        // Twice the light, and half of it, in the light the levels stand for.
        for (stops, times) in [(1.0, 2.0), (-1.0, 0.5), (-3.0, 1.0 / 8.0)] {
            let got = tone(0.5, &|t| t.exposure = stops).powf(2.2) / 0.5f32.powf(2.2);
            assert!((got / times - 1.0).abs() < 0.02, "{stops}: {got}");
        }
        assert_eq!(tone(0.6, &|t| t.exposure = 3.0), 1.0);
        assert!(tone(0.05, &|t| t.blacks = -1.0) == 0.0 && tone(0.0, &|t| t.blacks = 1.0) > 0.1);
        assert!(tone(0.8, &|t| t.whites = 1.0) == 1.0 && tone(1.0, &|t| t.whites = -1.0) < 0.8);
        // Highlights and Shadows keep black and white where they are.
        for v in [0.0, 1.0] {
            assert!((tone(v, &|t| t.highlights = 1.0) - v).abs() < 1e-3 && (tone(v, &|t| t.shadows = -1.0) - v).abs() < 1e-3);
        }
    }

    #[test]
    fn highlights_start_gently_and_keep_colors() {
        let one = |p: Rgb, v: f32| edited(&picture(4, 4, |_, _| p), |e| e.tune.highlights = v).px[0];
        for v in [-0.2, 0.2] { assert!((one([0.75; 3], v)[0] - 0.75).abs() < 0.03, "{v}"); }
        let steps: Vec<f32> = (-20..=20).filter(|i| *i != 0).map(|i| one([0.75; 3], i as f32 / 20.0)[0]).collect();
        assert!(steps.windows(2).all(|s| s[1] > s[0] && s[1] - s[0] < 0.035), "{steps:?}");
        // A bright orange stays orange, with nothing cut off.
        let orange = one([1.0, 0.75, 0.4], 1.0);
        assert!(orange[0] <= 1.0 && orange[0] - orange[1] > 0.05 && orange[1] - orange[2] > 0.1, "{orange:?}");
    }

    #[test]
    fn clipping_shows_only_what_is_lost() {
        let src = picture(3, 1, |x, _| if x < 0.3 { [1.0, 0.5, 0.0] } else if x < 0.6 { [0.5; 3] } else { [0.9, 0.9, 0.1] });
        let show = |end, exposure| edited(&src, |e| { e.clipping = Some(end); e.tune.exposure = exposure; }).px;
        assert_eq!(show(Clipping::Highlights, 0.0), [[1.0, 0.0, 0.0], [0.0; 3], [0.0; 3]]);
        assert_eq!(show(Clipping::Shadows, 0.0), [[1.0, 1.0, 0.0], [1.0; 3], [1.0; 3]]);
        assert_eq!(show(Clipping::Highlights, 1.0)[2], [1.0, 1.0, 0.0]);
    }

    /// Highlights used to turn what Whites had blown out into a flat gray, which then didn't count.
    #[test]
    fn whites_and_highlights_agree_on_what_is_blown_out() {
        let src = picture(3, 1, |x, _| if x < 0.3 { [0.98; 3] } else if x < 0.6 { [0.75; 3] } else { [0.3; 3] });
        let look = |whites: f32, highlights: f32, end| edited(&src, |e| {
            (e.tune.whites, e.tune.highlights, e.clipping) = (whites, highlights, end);
        }).px;
        let on = Some(Clipping::Highlights);
        assert_eq!(look(1.0, -1.0, on), [[1.0; 3], [0.0; 3], [0.0; 3]], "still blown out");
        assert_eq!(look(0.4, 0.0, on)[0], [1.0; 3]);
        assert_eq!(look(0.4, -1.0, on)[0], [0.0; 3], "brought back");
        // Brought back with its detail, not as one flat gray.
        let detail = picture(2, 1, |x, _| if x < 0.5 { [0.9; 3] } else { [0.98; 3] });
        let back = |highlights| { let p = edited(&detail, |e| { e.tune.whites = 0.5; e.tune.highlights = highlights; }).px; p[1][0] - p[0][0] };
        assert!(back(0.0) == 0.0 && back(-1.0) > 0.04, "{}", back(-1.0));
        // Strong colors don't jump when Highlights is first touched.
        let strong = picture(1, 1, |_, _| [1.0, 0.7, 0.2]);
        let [a, b] = [0.0, 0.01].map(|h| edited(&strong, |e| { e.tune.exposure = 1.0; e.tune.highlights = h; }).px[0]);
        assert!((0..3).all(|c| (a[c] - b[c]).abs() < 0.01), "{a:?} {b:?}");
    }

    #[test]
    fn edits_turn_with_the_photo() {
        let quarter = |p: &Pixels| Pixels { w: p.h, h: p.w, px: (0..p.w).flat_map(|y| (0..p.h).map(move |x| (x, y))).map(|(x, y)| p.px[(p.h - 1 - x) * p.w + y]).collect() };
        let src = busy();
        let mut e = Edits {
            lines: vec![[[0.3, 0.1], [0.27, 0.9]], [[0.7, 0.1], [0.74, 0.9]]], crop: Some([0.1, 0.2, 0.7, 0.9]), focus: Some([0.3, 0.4]),
            fixes: vec![Fix { kind: FixKind::Retouch, at: [0.4, 0.6], radius: 0.03 }], ..Default::default()
        };
        e.effects[Effect::SoftFocus.index()] = Some(Effect::SoftFocus.start());
        for lines in [[e.lines.clone(), vec![[[0.2, 0.7], [0.8, 0.74]]]].concat(), e.lines.clone(), vec![e.lines[0]], vec![]] {
            if lines.is_empty() { e.straighten = 5.0; }
            e.lines = lines;
            let (after, before) = (quarter(&render(&src, &e).pixels), render(&quarter(&src), &e.turned(1)).pixels);
            assert_eq!((after.w, after.h), (before.w, before.h));
            let off = after.px.iter().zip(&before.px).map(|(a, b)| (0..3).map(|c| (a[c] - b[c]).abs()).sum::<f32>()).sum::<f32>() / after.px.len() as f32;
            assert!(off < 0.03, "{off}");
        }
        let back = e.turned(3).turned(1).crop.unwrap();
        assert!(back.iter().zip(e.crop.unwrap()).all(|(a, b)| (a - b).abs() < 1e-5));
    }

    #[test]
    fn vibrance_helps_weak_colors_most_and_tint_can_be_picked() {
        let one = |p: Rgb, change: &dyn Fn(&mut Tuning)| edited(&picture(8, 8, |_, _| p), |e| change(&mut e.tune)).px[9];
        let color = |p: Rgb| p[0].max(p[1]).max(p[2]) - p[0].min(p[1]).min(p[2]);
        let grows = |p: Rgb| color(one(p, &|t| t.vibrance = 1.0)) / color(p);
        let (weak, strong, skin) = (grows([0.42, 0.46, 0.55]), grows([0.1, 0.2, 0.8]), grows([0.55, 0.48, 0.41]));
        assert!(weak > 1.6 && strong < 1.3 && strong >= 1.0 && skin < weak - 0.2, "{weak} {strong} {skin}");
        assert!(color(one([0.42, 0.46, 0.55], &|t| t.vibrance = -1.0)) < 0.06);
        assert_eq!(one([0.5; 3], &|t| t.vibrance = 1.0), [0.5; 3]);
        let (green, pink) = (one([0.5; 3], &|t| t.tint = -1.0), one([0.5; 3], &|t| t.tint = 1.0));
        assert!(green[1] > green[0] + 0.05 && green[1] > green[2] + 0.05 && pink[1] < pink[0] - 0.05);

        // Clicking something that should be grey makes it grey.
        for cast in [[0.55, 0.5, 0.42], [0.45, 0.54, 0.5], [0.48, 0.45, 0.55]] {
            let photo = picture(40, 30, |x, _| if x < 0.5 { cast } else { [0.2, 0.7, 0.3] });
            for auto_color in [false, true] {
                let mut e = Edits { auto_color, ..Default::default() };
                (e.tune.temperature, e.tune.tint) = neutral(&photo, &e, [0.2, 0.5]).unwrap();
                let out = render(&photo, &e).pixels.px[40 * 15 + 8];
                assert!(auto_color || color(out) < 0.01, "{cast:?} {out:?}");
            }
        }
        assert!(neutral(&picture(9, 9, |_, _| [0.0; 3]), &Edits::default(), [0.5, 0.5]).is_none());
        assert!(neutral(&picture(9, 9, |_, _| [1.0; 3]), &Edits::default(), [1.0, 1.0]).is_none());
    }

    #[test]
    fn texture_and_clarity_work_on_detail_and_leave_plain_areas() {
        let plain = picture(200, 150, |_, _| [0.4; 3]);
        // Fine ripples on the left half, broad ones on the right.
        let src = picture(600, 400, |x, _| [0.5 + 0.05 * (x * if x < 0.5 { 900.0 } else { 90.0 }).sin(); 3]);
        let ripple = |p: &Pixels, from: usize| (from..from + 200).map(|x| (p.px[200 * 600 + x][0] - 0.5).abs()).sum::<f32>();
        for change in [(|t: &mut Tuning, v: f32| t.texture = v) as fn(&mut Tuning, f32), |t, v| t.clarity = v] {
            assert!(edited(&plain, |e| change(&mut e.tune, 1.0)).px.iter().all(|p| (p[0] - 0.4).abs() < 1e-3));
            let (more, less) = (edited(&src, |e| change(&mut e.tune, 1.0)), edited(&src, |e| change(&mut e.tune, -1.0)));
            assert!(ripple(&more, 50) > 1.2 * ripple(&src, 50) && ripple(&less, 50) < 0.8 * ripple(&src, 50));
        }
        let gain = |change: fn(&mut Tuning)| ripple(&edited(&src, |e| change(&mut e.tune)), 350) / ripple(&src, 350);
        assert!(gain(|t| t.clarity = 1.0) > gain(|t| t.texture = 1.0) + 0.1, "clarity is for larger shapes");
    }

    #[test]
    fn contrast_and_dehaze_spread_the_tones() {
        let spread = |p: &Pixels| {
            let l: Vec<f32> = p.px.iter().map(|p| luma(*p)).collect();
            let mean = l.iter().sum::<f32>() / l.len() as f32;
            (l.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / l.len() as f32).sqrt()
        };
        let src = busy();
        assert!(spread(&edited(&src, |e| e.tune.contrast = 0.7)) > spread(&src) * 1.2);
        assert!(spread(&edited(&src, |e| e.tune.contrast = -0.7)) < spread(&src) * 0.7);
        // A scene behind haze gets nearer to how it looked, and a clear one with real blacks stays.
        let clear = picture(300, 200, |x, y| if (x * 20.0) as i32 % 2 == 0 { [0.5 * y, 0.3, 0.02] } else { [0.02, 0.4 * x, 0.5] });
        // Thicker towards the top, as it is towards the horizon.
        let mut hazy = clear.clone();
        for (i, p) in hazy.px.iter_mut().enumerate() { *p = mix(*p, [0.85, 0.87, 0.9], 0.9 - 0.5 * (i / 300) as f32 / 200.0); }
        let away = |a: &Pixels| a.px.iter().zip(&clear.px).map(|(a, b)| (0..3).map(|c| (a[c] - b[c]).abs()).sum::<f32>()).sum::<f32>();
        let out = edited(&hazy, |e| e.tune.dehaze = 1.0);
        assert!(spread(&out) > spread(&hazy) * 1.3 && away(&out) < away(&hazy) * 0.7, "{} {}", away(&out), away(&hazy));
        assert!(away(&edited(&clear, |e| e.tune.dehaze = 1.0)) / (clear.px.len() as f32) < 0.1);
        assert!(spread(&edited(&clear, |e| e.tune.dehaze = -1.0)) < spread(&clear) * 0.7);
    }

    #[test]
    fn soft_focus_stays_sharp_at_the_picked_spot_whatever_the_crop() {
        let src = busy();
        let spot = [0.3, 0.6];
        for (effect, straighten, crop) in [
            (Effect::SoftFocus, 0.0, None), (Effect::SoftFocus, 8.0, Some([0.1, 0.2, 0.7, 0.9])), (Effect::ZoomBlur, 0.0, None),
        ] {
            let base = Edits { straighten, crop, ..Default::default() };
            let there = base.from_original(spot, (src.w, src.h));
            let back = base.to_original(there, (src.w, src.h));
            assert!((0..2).all(|i| (back[i] - spot[i]).abs() < 1e-4), "{back:?}");
            let mut soft = Edits { focus: Some(spot), ..base.clone() };
            soft.effects[effect.index()] = Some(if effect == Effect::SoftFocus { [1.0, 0.5, 0.4, 0.0, 0.0] } else { [1.0, 0.4, 0.0, 0.0, 0.0] });
            let (before, after) = (render(&src, &base).pixels, render(&src, &soft).pixels);
            let change = |at: [f32; 2]| {
                let i = (at[1] * after.h as f32) as usize * after.w + (at[0] * after.w as f32) as usize;
                (i..i + 8).map(|i| (before.px[i][0] - after.px[i][0]).abs()).fold(0.0, f32::max)
            };
            assert_eq!(change(there), 0.0);
            assert!(change([0.9, 0.05]) > 0.005);
        }
    }

    #[test]
    fn auto_fixes_stretch_a_flat_picture_and_remove_a_tint() {
        let flat = picture(200, 200, |x, _| [0.4 + 0.2 * x; 3]);
        let out = edited(&flat, |e| e.auto_contrast = true);
        let (lo, hi) = out.px.iter().fold((1.0f32, 0.0f32), |(a, b), p| (a.min(p[0]), b.max(p[0])));
        assert!(hi - lo > 0.4, "{lo} {hi}");
        let blue = picture(200, 200, |x, y| [0.35 + 0.2 * x, 0.4 + 0.2 * y, 0.6 + 0.1 * x]);
        let spread = |p: &Pixels| { let m = mean(p); m.iter().cloned().fold(0.0, f32::max) - m.iter().cloned().fold(1.0, f32::min) };
        assert!(spread(&edited(&blue, |e| e.auto_color = true)) < spread(&blue) * 0.5);
    }

    #[test]
    fn straightening_leaves_no_empty_corners_and_turns_clockwise() {
        for (w, h) in [(300, 200), (200, 300), (250, 250)] {
            for degrees in [-15.0f32, -3.0, 7.0, 15.0] {
                let e = Edits { straighten: degrees, ..Default::default() };
                for at in [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]] {
                    let [x, y] = e.to_original(at, (w, h));
                    assert!((-1e-4..=1.0001).contains(&x) && (-1e-4..=1.0001).contains(&y), "{w}x{h} {degrees}: {x} {y}");
                }
            }
        }
        // Something right of the middle goes down when the picture is turned clockwise.
        let e = Edits { straighten: 10.0, ..Default::default() };
        assert!(e.to_original([0.9, 0.5], (300, 200))[1] < 0.5);
    }

    #[test]
    fn one_line_turns_the_picture_and_two_put_it_right() {
        let size = (300, 200);
        // Where the ends of a line are in the result, in pixels.
        let ends = |e: &Edits, line: &Line| line.map(|p| { let [x, y] = e.from_original(p, size); [x * 300.0, y * 200.0] });
        let level = |[a, b]: [[f32; 2]; 2]| (a[1] - b[1]).abs() < 0.05;
        let upright = |[a, b]: [[f32; 2]; 2]| (a[0] - b[0]).abs() < 0.05;
        let floor = [[0.2, 0.70], [0.8, 0.78]];
        let (left, right) = ([[0.25, 0.2], [0.2, 0.9]], [[0.9, 0.85], [0.8, 0.15]]);
        let shelf = [[0.8, 0.2], [0.3, 0.25]];
        let with = |lines: &[Line]| Edits { lines: lines.to_vec(), ..Default::default() };

        let turned = with(&[floor]);
        assert!(level(ends(&turned, &floor)));
        assert!(upright(ends(&with(&[left]), &left)));
        // Only turned: a square corner stays square.
        let corner = [[0.5, 0.5], [0.6, 0.5], [0.5, 0.65]].map(|p| { let [x, y] = turned.from_original(p, size); [x * 300.0, y * 200.0] });
        let (a, b) = ([corner[1][0] - corner[0][0], corner[1][1] - corner[0][1]], [corner[2][0] - corner[0][0], corner[2][1] - corner[0][1]]);
        assert!((a[0] * b[0] + a[1] * b[1]).abs() < 0.5);

        for (lines, checks) in [([left, right], [true, true]), ([floor, shelf], [false, false]), ([floor, left], [false, true]), ([right, floor], [true, false])] {
            assert!(Edits::lines_fit(&lines, size), "{lines:?}");
            let e = with(&lines);
            for (line, up) in lines.iter().zip(checks) {
                let now = ends(&e, line);
                assert!(if up { upright(now) } else { level(now) }, "{line:?}: {now:?}");
            }
            // The original covers all of the result, and places are found both ways.
            for at in [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0], [0.3, 0.6]] {
                let [x, y] = e.to_original(at, size);
                assert!((-1e-3..=1.001).contains(&x) && (-1e-3..=1.001).contains(&y), "{lines:?}: {x} {y}");
                let back = e.from_original([x, y], size);
                assert!((back[0] - at[0]).abs() < 1e-3 && (back[1] - at[1]).abs() < 1e-3);
            }
            let out = render(&scene(), &e).pixels;
            assert_eq!((out.w, out.h), size);
            assert!(!e.is_none() && !e.geometry().is_none());
        }
        // Parallel lines only need turning.
        let both = with(&[[[0.2, 0.2], [0.25, 0.8]], [[0.7, 0.2], [0.75, 0.8]]]);
        assert!(upright(ends(&both, &both.lines[0])) && upright(ends(&both, &both.lines[1])));
        // Three lines, in any order: walls that lean and a floor that slopes, and the other way round.
        for (pair, third, ups) in [([left, right], floor, [true, true, false]), ([floor, shelf], left, [false, false, true])] {
            assert!(!level(ends(&with(&pair), &third)) && !upright(ends(&with(&pair), &third)));
            for order in [[0, 1, 2], [0, 2, 1], [2, 0, 1], [2, 1, 0]] {
                let lines = order.map(|i| [pair[0], pair[1], third][i]);
                assert!(Edits::lines_fit(&lines, size), "{lines:?}");
                let e = with(&lines);
                for (line, i) in lines.iter().zip(order) {
                    let now = ends(&e, line);
                    assert!(if ups[i] { upright(now) } else { level(now) }, "{line:?}: {now:?}");
                }
                for at in [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0], [0.3, 0.6]] {
                    let [x, y] = e.to_original(at, size);
                    assert!((-1e-3..=1.001).contains(&x) && (-1e-3..=1.001).contains(&y), "{lines:?}: {x} {y}");
                }
            }
        }
        let wall = [[0.5, 0.2], [0.49, 0.8]];
        assert!(!Edits::lines_fit(&[left, wall, right], size));
        assert_eq!([Edits::all_one_way(&[left, wall, right], size), Edits::all_one_way(&[floor, shelf], size), Edits::all_one_way(&[floor, left], size)], [Some(false), Some(true), None]);
        // Lines that can't be put right together are refused, and drawn anyway they do no harm.
        for lines in [[floor, floor], [[[0.1, 0.1], [0.6, 0.8]], [[0.1, 0.1], [0.65, 0.75]]], [[[0.45, 0.1], [0.1, 0.9]], [[0.55, 0.1], [0.9, 0.9]]]] {
            assert!(!Edits::lines_fit(&lines, size), "{lines:?}");
            assert!(render(&scene(), &with(&lines)).pixels.px.iter().flatten().all(|v| v.is_finite()));
        }
    }

    #[test]
    fn a_click_on_the_edited_picture_finds_the_same_thing_in_the_original() {
        let src = scene();
        let e = Edits { straighten: 6.0, crop: Some([0.2, 0.3, 0.7, 0.9]), ..Default::default() };
        let out = render(&src, &e).pixels;
        assert_eq!((out.w, out.h), (150, 120));
        for at in [[0.1, 0.2], [0.5, 0.5], [0.85, 0.7]] {
            let [x, y] = e.to_original(at, (src.w, src.h));
            let a = src.sample(x * src.w as f32, y * src.h as f32);
            let b = out.sample(at[0] * out.w as f32, at[1] * out.h as f32);
            assert!((0..3).all(|c| (a[c] - b[c]).abs() < 0.01), "{a:?} {b:?}");
        }
    }

    #[test]
    fn red_eye_darkens_the_red_and_leaves_skin_and_everything_else() {
        let skin = [0.85, 0.62, 0.52];
        let inside = |x: f32, y: f32| ((x - 0.5).powi(2) + (y - 0.5).powi(2)).sqrt() < 0.05;
        let src = picture(200, 200, |x, y| if inside(x, y) { [0.75, 0.15, 0.17] } else { skin });
        let fix = Fix { kind: FixKind::RedEye, at: [0.5, 0.5], radius: 0.08 };
        let out = edited(&src, |e| e.fixes.push(fix));
        let mid = out.px[100 * 200 + 100];
        assert!(mid[0] < 0.2 && (mid[0] - mid[1]).abs() < 0.05, "{mid:?}");
        for (a, b) in src.px.iter().zip(&out.px).filter(|(a, _)| **a == skin) { assert_eq!(a, b); }
    }

    #[test]
    fn retouch_hides_a_spot_on_an_uneven_background() {
        let clean = scene();
        let spot = |x: f32, y: f32| ((x * 1.5 - 0.75).powi(2) + (y - 0.5).powi(2)).sqrt() < 0.03;
        let dirty = picture(300, 200, |x, y| if spot(x, y) { [0.05; 3] } else { [0.2 + 0.6 * x, 0.25 + 0.5 * y, 0.6 - 0.4 * x * y] });
        let worst = |a: &Pixels, b: &Pixels| a.px.iter().zip(&b.px)
            .map(|(a, b)| (0..3).map(|c| (a[c] - b[c]).abs()).fold(0.0, f32::max)).fold(0.0, f32::max);
        assert!(worst(&clean, &dirty) > 0.3);
        let out = edited(&dirty, |e| e.fixes.push(Fix { kind: FixKind::Retouch, at: [0.5, 0.5], radius: 0.04 }));
        assert!(worst(&clean, &out) < 0.03, "{}", worst(&clean, &out));
        // In a corner, and in a picture too small to copy from, nothing goes wrong.
        for (w, h, at) in [(300, 200, [0.0, 0.0]), (300, 200, [1.0, 1.0]), (8, 8, [0.5, 0.5])] {
            let p = picture(w, h, |x, y| [x, y, 0.5]);
            render(&p, &Edits { fixes: vec![Fix { kind: FixKind::Retouch, at, radius: 0.05 }], ..Default::default() });
        }
    }

    #[test]
    fn frames_go_round_the_photo_without_covering_it() {
        let src = scene();
        for style in [FrameStyle::Border, FrameStyle::Mat, FrameStyle::Instant, FrameStyle::Showcase] {
            for width in [0.0, 0.5, 1.0] {
                let mut framed = frame(style, width, [10, 20, 30]);
                // Only a border has a second one, and it goes outside the first.
                framed.outer_width = width * 0.7;
                framed.outer_color = [200, 100, 0];
                let e = Edits { frame: Some(framed), ..Default::default() };
                let out = render(&src, &e);
                assert!(out.pixels.w > src.w && out.pixels.h > src.h);
                if style == FrameStyle::Border {
                    let color = |c: [u8; 3]| c.map(|v| f32::from(v) / 255.0);
                    assert_eq!(out.pixels.px[0], color(if width > 0.0 { [200, 100, 0] } else { [10, 20, 30] }));
                    let beside = (out.inner[1] * out.pixels.h as f32).round() as usize * out.pixels.w + (out.inner[0] * out.pixels.w as f32).round() as usize - 1;
                    assert_eq!(out.pixels.px[beside], color([10, 20, 30]));
                }
                let (x, y) = ((out.inner[0] * out.pixels.w as f32).round() as usize, (out.inner[1] * out.pixels.h as f32).round() as usize);
                for row in [0, 77, 199] {
                    let from = (y + row) * out.pixels.w + x;
                    assert_eq!(out.pixels.px[from..from + src.w], src.px[row * src.w..(row + 1) * src.w]);
                }
            }
        }
    }

    #[test]
    fn a_print_size_gives_the_whole_picture_that_shape() {
        for style in [FrameStyle::Border, FrameStyle::Mat, FrameStyle::Instant, FrameStyle::Showcase] {
            for (w, h) in [(300, 200), (200, 300), (600, 200), (250, 250)] {
                let src = picture(w, h, |x, y| [x, y, 0.4]);
                for size in [[3.0, 5.0], [3.5, 5.0], [4.0, 6.0], [5.0, 7.0], [8.0, 10.0], [8.0, 12.0]] {
                    for turned in [false, true] {
                        let framed = Frame { size: Some(size), turned, outer_width: 0.3, ..frame(style, 0.4, [40; 3]) };
                        let out = render(&src, &Edits { frame: Some(framed.clone()), ..Default::default() });
                        let (fw, fh) = (out.pixels.w as f32, out.pixels.h as f32);
                        assert_eq!((out.pixels.w, out.pixels.h), framed_size(w, h, &framed));
                        let wanted = if (w >= h) != turned { size[1] / size[0] } else { size[0] / size[1] };
                        // To the nearest pixel.
                        assert!((fw - fh * wanted).abs() <= 0.5 * wanted.max(1.0) + 0.01, "{fw} x {fh} for {size:?}");
                        // All of the photo is still there, in the middle from left to right.
                        let [x0, y0, x1, y1] = out.inner;
                        assert_eq!(((x1 - x0) * fw).round() as usize, w);
                        assert_eq!(((y1 - y0) * fh).round() as usize, h);
                        assert!((x0 - (1.0 - x1)).abs() * fw <= 1.1 && y1 < 1.0);
                    }
                }
            }
        }
    }

    #[test]
    fn a_showcase_background_is_lightest_in_the_middle() {
        let src = picture(400, 100, |_, _| [0.0, 0.0, 1.0]);
        let framed = Frame { glow: 0.5, outer_width: 0.3, outer_color: [255; 3], size: Some([4.0, 6.0]), ..frame(FrameStyle::Showcase, 0.4, [41; 3]) };
        let out = render(&src, &Edits { frame: Some(framed), ..Default::default() });
        let (w, h) = (out.pixels.w, out.pixels.h);
        let level = |x: usize, y: usize| (0..100).map(|i| out.pixels.px[(y + i / 10) * w + x + i % 10][1] * 255.0).sum::<f32>() / 100.0;
        assert!((level(0, 0) - 41.0).abs() < 4.0, "{}", level(0, 0));
        let above_photo = (out.inner[1] * h as f32) as usize - 14;
        assert!(level(w / 2, above_photo) > level(w / 2, 0) + 10.0 && level(w / 2, 0) > level(0, 0) + 5.0);
        // The thin line touches the photo.
        let photo = ((out.inner[1] * h as f32).round() as usize + 50) * w + (out.inner[0] * w as f32).round() as usize;
        assert_eq!((out.pixels.px[photo - 1], out.pixels.px[photo]), ([1.0; 3], [0.0, 0.0, 1.0]));
    }

    #[test]
    fn a_tiny_picture_survives_everything() {
        for (w, h) in [(1, 1), (1, 9), (5, 2)] {
            let src = picture(w, h, |x, y| [x, y, 0.3]);
            let e = Edits {
                camera_start: None,
                raw_denoise: 0.0,
                lines: vec![[[0.2, 0.2], [0.25, 0.8]], [[0.7, 0.2], [0.65, 0.8]]],
                straighten: 9.0, crop: Some([0.4, 0.4, 0.5, 0.5]), auto_color: true, auto_contrast: true,
                tune: Tuning { exposure: 5.0, contrast: 1.0, highlights: 1.0, shadows: 1.0, whites: 1.0, blacks: 1.0, temperature: 1.0, tint: 1.0, vibrance: 1.0, saturation: 1.0, texture: 1.0, clarity: 1.0, dehaze: 1.0, noise: 1.0, color_noise: 1.0 },
                focus: Some([0.0, 1.0]), effects: [Some([1.0; MOST_CONTROLS]); Effect::ALL.len()],
                frame: Some(frame(FrameStyle::Mat, 1.0, [0; 3])),
                fixes: vec![Fix { kind: FixKind::RedEye, at: [0.5, 0.5], radius: 0.1 }],
                clipping: None,
            };
            let out = render(&src, &e).pixels;
            assert!(out.px.iter().flatten().all(|v| v.is_finite()));
            src.shrink(4);
        }
    }

    /// `cargo test --release edit_speed -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn edit_speed_at_preview_size() {
        let src = picture(2048, 1365, |x, y| [x, y, 0.5]);
        let time = |name: &str, e: Edits| {
            let t = std::time::Instant::now();
            render(&src, &e);
            println!("{name}: {:?}", t.elapsed());
        };
        time("straighten", Edits { straighten: 4.0, ..Default::default() });
        let tune = Tuning { exposure: 0.2, contrast: 0.3, shadows: 0.5, highlights: -0.3, vibrance: 0.3, ..Default::default() };
        time("tuning", Edits { tune, ..Default::default() });
        time("clarity and texture", Edits { tune: Tuning { clarity: 0.5, texture: 0.5, ..Default::default() }, ..Default::default() });
        time("dehaze", Edits { tune: Tuning { dehaze: 0.5, ..Default::default() }, ..Default::default() });
        for i in 0..Effect::ALL.len() {
            let mut e = Edits::default();
            e.effects[i] = Some(Effect::ALL[i].start());
            time(Effect::ALL[i].label(), e);
        }
        time("everything", Edits { straighten: 4.0, tune: Tuning { dehaze: 0.5, ..tune }, effects: [Some([0.5; MOST_CONTROLS]); Effect::ALL.len()], ..Default::default() });
        let t = std::time::Instant::now();
        Histogram::of(&src);
        println!("histogram: {:?}", t.elapsed());
    }
}
