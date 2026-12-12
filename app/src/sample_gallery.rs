//! The built-in Sample Gallery: original pictures drawn in code (no photographs or external
//! files), arranged in folders and preset with tags, ratings, picks, rejects and captions so
//! every main PicCraft feature can be tried, demonstrated and filmed without a real library.
//!
//! Nothing here touches the disk. Edits made to sample photos live in memory only, and
//! **Reset Sample Gallery** (or restarting PicCraft) restores the presets in this table.

use image::{imageops, Rgba, RgbaImage};

use crate::tags::PhotoFlag;

/// Virtual root folder shown at the top of the folder tree.
pub const SAMPLE_ROOT: &str = "sample://Sample Gallery";

/// Long edge, in pixels, of a sample photo's "original" size.
pub const SAMPLE_LONG_EDGE: u32 = 1280;
const SAMPLE_SHORT_EDGE: u32 = 860;

/// What a sample photo shows. Each scene is drawn by its own function below.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scene {
    AlpineSunrise,
    CoastalHorizon,
    DesertDunes,
    EveningFjord,
    AtriumGeometry,
    GlassPavilion,
    WarmSpectrum,
    NordicPalette,
    LakeReflection,
    AutumnHills,
    Lighthouse,
    CityNight,
    Flowers,
    Fireworks,
}

/// One built-in sample photo and the state it starts in (and returns to on reset).
#[derive(Debug, Clone, Copy)]
pub struct SampleSpec {
    /// Folder under the Sample Gallery root, using `/` between levels.
    pub folder: &'static str,
    pub file: &'static str,
    pub scene: Scene,
    /// Small differences between shots of the same scene (time of day, framing, colours).
    pub variant: u32,
    /// Taller than wide.
    pub portrait: bool,
    /// Stored turned on its side, so it can be fixed with Rot L / Rot R.
    pub sideways: bool,
    /// Date taken: year, month, day, hour, minute (local time).
    pub taken: (i32, u32, u32, u32, u32),
    pub tags: &'static [&'static str],
    pub rating: u8,
    pub flag: PhotoFlag,
    pub caption: &'static str,
}

impl SampleSpec {
    const fn new(
        folder: &'static str,
        file: &'static str,
        scene: Scene,
        variant: u32,
        taken: (i32, u32, u32, u32, u32),
    ) -> Self {
        Self {
            folder,
            file,
            scene,
            variant,
            portrait: false,
            sideways: false,
            taken,
            tags: &[],
            rating: 0,
            flag: PhotoFlag::None,
            caption: "",
        }
    }
    const fn tags(self, tags: &'static [&'static str]) -> Self {
        Self { tags, ..self }
    }
    const fn stars(self, rating: u8) -> Self {
        Self { rating, ..self }
    }
    const fn picked(self) -> Self {
        Self { flag: PhotoFlag::Picked, ..self }
    }
    const fn rejected(self) -> Self {
        Self { flag: PhotoFlag::Rejected, ..self }
    }
    const fn caption(self, caption: &'static str) -> Self {
        Self { caption, ..self }
    }
    const fn portrait(self) -> Self {
        Self { portrait: true, ..self }
    }
    const fn sideways(self) -> Self {
        Self { sideways: true, ..self }
    }

    /// Stable photo key. The first eight photos keep the keys they had before the gallery grew.
    pub fn key(&self) -> String {
        format!("sample://{}/{}", self.folder, self.file)
    }

    /// Folder key, for example `sample://Sample Gallery/Travel/Lighthouse Trip`.
    pub fn folder_key(&self) -> String {
        format!("{}/{}", SAMPLE_ROOT, self.folder)
    }

    /// Last folder level, for example `Lighthouse Trip`.
    pub fn folder_name(&self) -> &'static str {
        self.folder.rsplit('/').next().unwrap_or(self.folder)
    }

    /// Stored width and height of the "original".
    pub fn dimensions(&self) -> (u32, u32) {
        if self.portrait || self.sideways {
            (SAMPLE_SHORT_EDGE, SAMPLE_LONG_EDGE)
        } else {
            (SAMPLE_LONG_EDGE, SAMPLE_SHORT_EDGE)
        }
    }

    /// Date taken as Unix seconds. The table holds local wall-clock times, so a photo taken
    /// at 10:31 pm shows 10:31 pm in every time zone.
    pub fn taken_secs(&self) -> i64 {
        use chrono::TimeZone;
        let (y, m, d, h, min) = self.taken;
        let utc = days_from_civil(y, m, d) * 86_400 + i64::from(h) * 3_600 + i64::from(min) * 60;
        chrono::NaiveDate::from_ymd_opt(y, m, d)
            .and_then(|date| date.and_hms_opt(h, min, 0))
            .and_then(|naive| chrono::Local.from_local_datetime(&naive).earliest())
            .map(|local| local.timestamp())
            .unwrap_or(utc)
    }

    /// Plausible file size for display and sorting.
    pub fn file_size(&self, id: usize) -> u64 {
        let base = if self.file.ends_with(".png") { 420_000 } else { 260_000 };
        base + (id as u64 * 37_123) % 190_000
    }
}

use Scene::*;

const LANDSCAPES: &str = "Landscapes";
const ARCHITECTURE: &str = "Architecture";
const COLOR: &str = "Color Studies";
const LIGHTHOUSE: &str = "Travel/Lighthouse Trip";
const CITY: &str = "Travel/City Nights";
const GARDEN: &str = "Garden";
const CANADA_DAY: &str = "Celebrations/Canada Day 2024";
const UNSORTED: &str = "Unsorted";

/// Every sample photo, in display order. A photo's index here is its `PhotoSource::Sample` id.
///
/// What each group is for (see `PicCraft-notes` for the demo scripts):
/// - **Lighthouse Trip:** a burst of similar shots where only the first is tagged, for
///   copying a tag to many photos with +All; one pick, one crooked reject.
/// - **City Nights:** one shot is stored sideways, for Rot L / Rot R.
/// - **Garden:** portrait photos, flower colours for search, ratings for the Marks filter.
/// - **Canada Day 2024:** one date, for `date:` search and date sorting.
/// - **Unsorted:** untagged photos for tagging from scratch and tag suggestions.
/// - Captions, `.jpg` and `.png` names, and dates from 2022 to 2025 support every search prefix.
pub static SAMPLES: &[SampleSpec] = &[
    // The original eight (same keys and tags as before).
    SampleSpec::new(LANDSCAPES, "Alpine_Sunrise.png", AlpineSunrise, 0, (2023, 6, 14, 5, 42))
        .tags(&["Landscape", "Mountains", "Sunrise"])
        .stars(5)
        .picked()
        .caption("First light on the ridge"),
    SampleSpec::new(LANDSCAPES, "Coastal_Horizon.png", CoastalHorizon, 0, (2023, 8, 2, 7, 15))
        .tags(&["Landscape", "Water", "Sunrise"])
        .stars(4),
    SampleSpec::new(LANDSCAPES, "Desert_Dunes.png", DesertDunes, 0, (2022, 4, 19, 17, 30))
        .tags(&["Landscape", "Warm Light"])
        .stars(3),
    SampleSpec::new(LANDSCAPES, "Evening_Fjord.png", EveningFjord, 0, (2024, 2, 10, 22, 5))
        .tags(&["Landscape", "Mountains", "Water", "Aurora"])
        .stars(5)
        .caption("Northern lights over the fjord"),
    SampleSpec::new(ARCHITECTURE, "Atrium_Geometry.png", AtriumGeometry, 0, (2023, 3, 9, 11, 20))
        .tags(&["Architecture", "Geometry"])
        .stars(3),
    SampleSpec::new(ARCHITECTURE, "Glass_Pavilion.png", GlassPavilion, 0, (2023, 3, 9, 11, 48))
        .tags(&["Architecture", "Glass", "Geometry"])
        .stars(4),
    SampleSpec::new(COLOR, "Warm_Spectrum.png", WarmSpectrum, 0, (2022, 11, 3, 14, 0))
        .tags(&["Color Study", "Warm Light"]),
    SampleSpec::new(COLOR, "Nordic_Palette.png", NordicPalette, 0, (2022, 11, 3, 14, 10))
        .tags(&["Color Study", "Minimal"]),
    // More landscapes.
    SampleSpec::new(LANDSCAPES, "Lake_Reflection.jpg", LakeReflection, 0, (2024, 9, 21, 8, 3))
        .tags(&["Landscape", "Mountains", "Water"])
        .stars(4)
        .caption("Still water at the cabin"),
    SampleSpec::new(LANDSCAPES, "Lake_Dusk.jpg", LakeReflection, 1, (2024, 9, 21, 19, 26))
        .tags(&["Landscape", "Mountains", "Water"]),
    SampleSpec::new(LANDSCAPES, "Autumn_Hills.jpg", AutumnHills, 0, (2023, 10, 8, 15, 12))
        .tags(&["Landscape", "Autumn"])
        .stars(3),
    SampleSpec::new(LANDSCAPES, "Autumn_Valley.jpg", AutumnHills, 1, (2023, 10, 8, 15, 40))
        .tags(&["Landscape", "Autumn"]),
    // A burst of six lighthouse shots: only the first is tagged.
    SampleSpec::new(LIGHTHOUSE, "Lighthouse_01.jpg", Lighthouse, 0, (2024, 7, 12, 18, 2))
        .tags(&["Lighthouse"]),
    SampleSpec::new(LIGHTHOUSE, "Lighthouse_02.jpg", Lighthouse, 1, (2024, 7, 12, 18, 4)),
    SampleSpec::new(LIGHTHOUSE, "Lighthouse_03.jpg", Lighthouse, 2, (2024, 7, 12, 18, 9))
        .stars(5)
        .picked()
        .caption("Golden hour at the point"),
    SampleSpec::new(LIGHTHOUSE, "Lighthouse_04.jpg", Lighthouse, 3, (2024, 7, 12, 18, 15)),
    SampleSpec::new(LIGHTHOUSE, "Lighthouse_05.jpg", Lighthouse, 4, (2024, 7, 12, 18, 21))
        .rejected()
        .caption("Crooked horizon"),
    SampleSpec::new(LIGHTHOUSE, "Lighthouse_06.jpg", Lighthouse, 5, (2024, 7, 12, 18, 30)),
    // City at night: the second shot is stored sideways.
    SampleSpec::new(CITY, "City_Night_01.jpg", CityNight, 0, (2025, 3, 5, 21, 10))
        .tags(&["City", "Night"])
        .stars(4),
    SampleSpec::new(CITY, "City_Night_02.jpg", CityNight, 1, (2025, 3, 5, 21, 18))
        .tags(&["City", "Night"])
        .sideways(),
    SampleSpec::new(CITY, "City_Night_03.jpg", CityNight, 2, (2025, 3, 5, 21, 31))
        .tags(&["City", "Night"])
        .stars(2),
    SampleSpec::new(CITY, "Skyline_Moonrise.jpg", CityNight, 3, (2025, 3, 5, 22, 2))
        .tags(&["City", "Night", "Moon"])
        .stars(5)
        .picked()
        .caption("Moonrise over downtown"),
    // Garden: tall photos and flower colours.
    SampleSpec::new(GARDEN, "Red_Tulips.jpg", Flowers, 0, (2025, 5, 4, 10, 12))
        .portrait()
        .tags(&["Flowers", "Garden", "Red"])
        .stars(4),
    SampleSpec::new(GARDEN, "Yellow_Daffodils.jpg", Flowers, 1, (2025, 4, 20, 9, 45))
        .portrait()
        .tags(&["Flowers", "Garden", "Yellow"])
        .stars(3),
    SampleSpec::new(GARDEN, "Purple_Asters.jpg", Flowers, 2, (2025, 9, 14, 16, 5))
        .tags(&["Flowers", "Garden", "Purple"])
        .stars(5)
        .picked()
        .caption("Bees love these"),
    SampleSpec::new(GARDEN, "Pink_Peonies.jpg", Flowers, 3, (2025, 6, 8, 11, 30))
        .portrait()
        .tags(&["Flowers", "Garden", "Pink"])
        .stars(2),
    SampleSpec::new(GARDEN, "Orange_Poppies.jpg", Flowers, 4, (2025, 6, 22, 18, 50))
        .tags(&["Flowers", "Garden", "Orange"])
        .stars(1),
    SampleSpec::new(GARDEN, "White_Daisies.jpg", Flowers, 5, (2025, 7, 1, 12, 0))
        .portrait()
        .tags(&["Flowers", "Garden", "White"])
        .rejected(),
    // One evening's fireworks.
    SampleSpec::new(CANADA_DAY, "Fireworks_01.jpg", Fireworks, 0, (2024, 7, 1, 22, 31))
        .tags(&["Fireworks", "Night", "Celebration"])
        .stars(3),
    SampleSpec::new(CANADA_DAY, "Fireworks_02.jpg", Fireworks, 1, (2024, 7, 1, 22, 33))
        .tags(&["Fireworks", "Night", "Celebration"])
        .stars(5)
        .picked()
        .caption("The grand finale"),
    SampleSpec::new(CANADA_DAY, "Fireworks_03.jpg", Fireworks, 2, (2024, 7, 1, 22, 34))
        .tags(&["Fireworks", "Night", "Celebration"]),
    SampleSpec::new(CANADA_DAY, "Fireworks_04.jpg", Fireworks, 3, (2024, 7, 1, 22, 36))
        .tags(&["Fireworks", "Night", "Celebration"])
        .stars(4),
    // Untagged, unrated photos to organize from scratch.
    SampleSpec::new(UNSORTED, "IMG_2041.jpg", LakeReflection, 2, (2025, 8, 16, 7, 55)),
    SampleSpec::new(UNSORTED, "IMG_2057.jpg", Flowers, 6, (2025, 8, 17, 13, 20)),
    SampleSpec::new(UNSORTED, "IMG_2063.jpg", AutumnHills, 2, (2025, 8, 18, 17, 2)),
    SampleSpec::new(UNSORTED, "IMG_2078.jpg", CityNight, 4, (2025, 8, 19, 21, 44)),
    SampleSpec::new(UNSORTED, "IMG_2090.jpg", Lighthouse, 6, (2025, 8, 20, 19, 15)),
];

/// Looks up a sample photo by its `PhotoSource::Sample` id.
pub fn spec(id: usize) -> Option<&'static SampleSpec> {
    SAMPLES.get(id)
}

/// Draws sample photo `id` with its long edge `long_edge` pixels, at its own aspect ratio and
/// (for the deliberately sideways photo) turned on its side.
pub fn render_sample_image(id: usize, long_edge: u32) -> RgbaImage {
    let Some(spec) = spec(id) else {
        return RgbaImage::from_pixel(long_edge.max(1), long_edge.max(1), Rgba([200, 200, 200, 255]));
    };
    let long = long_edge.max(2);
    let short = ((long as f32) * SAMPLE_SHORT_EDGE as f32 / SAMPLE_LONG_EDGE as f32).round() as u32;
    // The scene itself is drawn upright; a sideways photo is turned afterwards.
    let (w, h) = if spec.portrait { (short, long) } else { (long, short) };
    let img = draw_scene(spec.scene, spec.variant, w.max(1), h.max(1));
    if spec.sideways {
        imageops::rotate270(&img)
    } else {
        img
    }
}

fn draw_scene(scene: Scene, v: u32, width: u32, height: u32) -> RgbaImage {
    let mut img = RgbaImage::new(width, height);
    let wf = width as f32;
    let hf = height as f32;
    let aspect = wf / hf;
    for y in 0..height {
        let ny = y as f32 / hf;
        for x in 0..width {
            let nx = x as f32 / wf;
            let (r, g, b) = match scene {
                AlpineSunrise => sample_alpine_sunrise(nx, ny),
                CoastalHorizon => sample_coastal_horizon(nx, ny),
                DesertDunes => sample_desert_dunes(nx, ny),
                EveningFjord => sample_evening_fjord(nx, ny),
                AtriumGeometry => sample_atrium_geometry(nx, ny),
                GlassPavilion => sample_glass_pavilion(nx, ny),
                WarmSpectrum => sample_warm_spectrum(nx, ny),
                NordicPalette => sample_nordic_palette(nx, ny),
                LakeReflection => lake_reflection(nx, ny, v),
                AutumnHills => autumn_hills(nx, ny, v),
                Lighthouse => lighthouse(nx, ny, aspect, v),
                CityNight => city_night(nx, ny, aspect, v),
                Flowers => flowers(nx, ny, aspect, v),
                Fireworks => fireworks(nx, ny, aspect, v),
            };
            img.put_pixel(
                x,
                y,
                Rgba([
                    (r.clamp(0.0, 1.0) * 255.0) as u8,
                    (g.clamp(0.0, 1.0) * 255.0) as u8,
                    (b.clamp(0.0, 1.0) * 255.0) as u8,
                    255,
                ]),
            );
        }
    }
    img
}

/// Days since 1970-01-01 for a proleptic Gregorian date.
fn days_from_civil(y: i32, m: u32, d: u32) -> i64 {
    let y = i64::from(y) - i64::from(m <= 2);
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let m = i64::from(m);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Deterministic pseudo-random value in `0.0..1.0`.
fn hash2(a: u32, b: u32) -> f32 {
    let mut h = a.wrapping_mul(0x9E37_79B1) ^ b.wrapping_mul(0x85EB_CA77);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^= h >> 15;
    (h & 0x00FF_FFFF) as f32 / 16_777_216.0
}

fn add_rgb(a: (f32, f32, f32), b: (f32, f32, f32), k: f32) -> (f32, f32, f32) {
    (a.0 + b.0 * k, a.1 + b.1 * k, a.2 + b.2 * k)
}

fn lake_reflection(nx: f32, ny: f32, v: u32) -> (f32, f32, f32) {
    let horizon = 0.56;
    let dusk = (v % 3) as f32 * 0.5;
    let scene_at = |x: f32, y: f32| -> (f32, f32, f32) {
        let top = lerp_rgb((0.30, 0.55, 0.85), (0.30, 0.25, 0.50), dusk);
        let bottom = lerp_rgb((0.85, 0.92, 0.97), (0.98, 0.62, 0.42), dusk);
        let mut col = lerp_rgb(top, bottom, (y / horizon).min(1.0));
        let far = 0.40 - 0.10 * (x * 5.0 + 1.0).sin().abs() - 0.04 * (x * 13.0).sin();
        let near = 0.47 - 0.07 * (x * 3.3 + 2.0).cos().abs() - 0.03 * (x * 17.0 + 1.0).sin();
        if y > near {
            col = lerp_rgb((0.12, 0.26, 0.20), (0.08, 0.17, 0.14), dusk);
        } else if y > far {
            col = lerp_rgb((0.42, 0.50, 0.62), (0.36, 0.30, 0.42), dusk);
            if y < far + 0.025 && far < 0.33 {
                col = lerp_rgb(col, (0.96, 0.96, 0.98), 0.75);
            }
        }
        col
    };
    if ny < horizon {
        scene_at(nx, ny)
    } else {
        let depth = (ny - horizon) / (1.0 - horizon);
        let ripple = 0.006 * (ny * 140.0).sin() * depth;
        let mirrored = scene_at(nx + ripple, 2.0 * horizon - ny);
        let water = lerp_rgb((0.10, 0.22, 0.30), (0.05, 0.10, 0.16), depth);
        lerp_rgb(mirrored, water, 0.25 + depth * 0.45)
    }
}

fn autumn_hills(nx: f32, ny: f32, v: u32) -> (f32, f32, f32) {
    let shift = v as f32 * 1.7;
    let mut col = lerp_rgb((0.42, 0.62, 0.86), (0.92, 0.90, 0.82), (ny * 1.6).min(1.0));
    let layers = [
        (0.46, 0.05, 2.1, (0.55, 0.47, 0.40)),
        (0.58, 0.07, 3.0, (0.86, 0.48, 0.16)),
        (0.70, 0.06, 4.2, (0.74, 0.22, 0.12)),
        (0.82, 0.05, 5.5, (0.80, 0.62, 0.18)),
    ];
    for (i, (base, amp, freq, c)) in layers.iter().enumerate() {
        let edge = base - amp * (nx * freq + shift + i as f32).sin();
        if ny > edge {
            let cell = hash2((nx * 220.0) as u32 + i as u32 * 977, (ny * 160.0) as u32 + v * 31);
            let speckle = 0.80 + 0.35 * cell;
            let shade = 1.0 - (ny - edge) * 0.8;
            col = (c.0 * speckle * shade, c.1 * speckle * shade, c.2 * speckle * shade);
        }
    }
    col
}

fn lighthouse(nx: f32, ny: f32, aspect: f32, v: u32) -> (f32, f32, f32) {
    // Variant 4 is the crooked reject: rotate the whole frame a few degrees.
    let (nx, ny) = if v == 4 {
        let a: f32 = 0.10;
        let (cx, cy) = (nx - 0.5, (ny - 0.5) / aspect);
        let rx = cx * a.cos() - cy * a.sin();
        let ry = cx * a.sin() + cy * a.cos();
        (rx + 0.5, ry * aspect + 0.5)
    } else {
        (nx, ny)
    };
    let t = (v % 6) as f32 / 5.0;
    let tower_x = 0.60 + ((v % 6) as f32 - 2.5) * 0.018;
    let horizon = 0.60;

    let top = lerp_rgb((0.28, 0.52, 0.82), (0.30, 0.24, 0.48), t);
    let low = lerp_rgb((0.86, 0.91, 0.96), (0.99, 0.62, 0.34), t);
    let mut col = if ny < horizon {
        let sky = lerp_rgb(top, low, (ny / horizon).max(0.0).powf(1.3));
        let sun = ((nx - 0.18).powi(2) * aspect * aspect + (ny - (0.22 + 0.30 * t)).powi(2)).sqrt();
        lerp_rgb(sky, (1.0, 0.93, 0.75), (1.0 - sun * 9.0).max(0.0))
    } else {
        let d = (ny - horizon) / (1.0 - horizon);
        let sea = lerp_rgb((0.14, 0.40, 0.58), (0.06, 0.20, 0.32), d);
        let glint = ((nx * 30.0 + ny * 70.0).sin() * 0.5 + 0.5).powi(6);
        lerp_rgb(sea, low, glint * 0.35)
    };

    // Rocky headland on the right.
    let land_top = 0.50 + 1.1 * (tower_x - 0.08 - nx).max(0.0) + 0.012 * (nx * 47.0).sin();
    if ny > land_top && nx > tower_x - 0.24 {
        let shade = hash2((nx * 300.0) as u32, (ny * 300.0) as u32) * 0.08;
        col = lerp_rgb((0.30, 0.32, 0.26), (0.18, 0.19, 0.16), (ny - land_top) * 2.5);
        col = add_rgb(col, (1.0, 1.0, 1.0), shade);
    }

    // Tower with red and white bands, lantern room and cap.
    let base_y = 0.52;
    let top_y = 0.20;
    if ny > top_y && ny < base_y {
        let half = (0.020 + 0.016 * (ny - top_y) / (base_y - top_y)) / aspect;
        let dx = nx - tower_x;
        if dx.abs() < half {
            let band = (((ny - top_y) / 0.055) as i32) % 2 == 0;
            let lit = 1.0 - (dx / half) * 0.35;
            let c = if band { (0.80, 0.16, 0.14) } else { (0.96, 0.95, 0.92) };
            col = (c.0 * lit, c.1 * lit, c.2 * lit);
        }
    }
    let lamp_half = 0.022 / aspect;
    if ny > 0.155 && ny <= top_y && (nx - tower_x).abs() < lamp_half {
        col = lerp_rgb((0.20, 0.20, 0.22), (1.0, 0.90, 0.55), 0.35 + 0.6 * t);
    }
    let cap = 0.155 - (nx - tower_x).abs() * aspect * 0.9;
    if ny > cap && ny <= 0.155 && (nx - tower_x).abs() < lamp_half * 1.3 {
        col = (0.12, 0.12, 0.14);
    }
    // Lamp glow at dusk.
    let glow = ((nx - tower_x).powi(2) * aspect * aspect + (ny - 0.178).powi(2)).sqrt();
    add_rgb(col, (1.0, 0.85, 0.45), (1.0 - glow * 14.0).max(0.0) * t * 0.9)
}

fn city_night(nx: f32, ny: f32, aspect: f32, v: u32) -> (f32, f32, f32) {
    let mut col = lerp_rgb((0.03, 0.05, 0.14), (0.28, 0.14, 0.32), ny.powf(1.5));
    let star = hash2((nx * 400.0) as u32, (ny * 300.0) as u32 + v * 7919);
    if star > 0.9975 && ny < 0.55 {
        col = (0.9, 0.9, 1.0);
    }
    let moon_x = 0.15 + 0.17 * (v % 5) as f32;
    let moon_y = if v == 3 { 0.30 } else { 0.16 };
    let md = ((nx - moon_x).powi(2) * aspect * aspect + (ny - moon_y).powi(2)).sqrt();
    if md < 0.06 {
        col = lerp_rgb((0.98, 0.96, 0.86), (0.85, 0.83, 0.74), md / 0.06);
    } else {
        col = add_rgb(col, (0.5, 0.5, 0.6), (1.0 - md * 5.0).max(0.0) * 0.25);
    }

    let columns = 16.0;
    let ix = (nx * columns + v as f32 * 0.37) as u32;
    let height = 0.25 + 0.42 * hash2(ix, v * 13 + 5);
    let roof = 1.0 - height;
    if ny > roof {
        let shade = 0.06 + 0.06 * hash2(ix, 99);
        col = (shade, shade * 1.05, shade * 1.4);
        let fx = (nx * columns + v as f32 * 0.37).fract();
        let wy = (ny * 48.0).fract();
        let wx = (fx * 5.0).fract();
        if fx > 0.08 && fx < 0.92 && wx > 0.25 && wx < 0.7 && wy > 0.3 && wy < 0.75 {
            let cell = hash2((nx * columns * 5.0 + v as f32) as u32, (ny * 48.0) as u32);
            if cell > 0.55 {
                col = lerp_rgb((1.0, 0.82, 0.45), (0.75, 0.88, 1.0), hash2(cell.to_bits(), 3));
            }
        }
    }
    col
}

fn flowers(nx: f32, ny: f32, aspect: f32, v: u32) -> (f32, f32, f32) {
    let palettes = [
        ((0.86, 0.12, 0.16), (0.98, 0.84, 0.30)), // red
        ((0.98, 0.84, 0.18), (0.95, 0.55, 0.10)), // yellow
        ((0.55, 0.30, 0.78), (0.98, 0.82, 0.25)), // purple
        ((0.96, 0.58, 0.72), (0.98, 0.88, 0.55)), // pink
        ((0.97, 0.45, 0.10), (0.20, 0.12, 0.10)), // orange
        ((0.97, 0.97, 0.95), (0.98, 0.78, 0.12)), // white
        ((0.70, 0.45, 0.90), (0.98, 0.90, 0.40)), // lilac
    ];
    let (petal, centre) = palettes[(v as usize) % palettes.len()];
    let mut col = lerp_rgb((0.36, 0.58, 0.30), (0.12, 0.28, 0.14), ny);
    // Soft background blobs.
    for k in 0..6 {
        let bx = hash2(v * 31 + k, 1);
        let by = hash2(v * 31 + k, 2);
        let d = ((nx - bx).powi(2) * aspect * aspect + (ny - by).powi(2)).sqrt();
        col = lerp_rgb(col, (0.55, 0.74, 0.40), (1.0 - d * 5.0).max(0.0) * 0.35);
    }
    let count = 5;
    for k in 0..count {
        let cx = 0.12 + 0.76 * hash2(v * 101 + k, 11);
        let cy = 0.18 + 0.55 * hash2(v * 101 + k, 12);
        let r = 0.07 + 0.06 * hash2(v * 101 + k, 13);
        let dx = (nx - cx) * aspect;
        let dy = ny - cy;
        // Stem.
        if dy > 0.0 && dx.abs() < 0.006 {
            col = (0.18, 0.45, 0.16);
        }
        let dist = (dx * dx + dy * dy).sqrt();
        let petals = 6.0 + (k % 3) as f32 * 2.0;
        let ang = dy.atan2(dx);
        let edge = r * (0.62 + 0.38 * (petals * ang * 0.5).cos().abs());
        if dist < r * 0.24 {
            col = lerp_rgb(centre, (0.0, 0.0, 0.0), dist / (r * 0.24) * 0.3);
        } else if dist < edge {
            let shade = 0.75 + 0.25 * (1.0 - dist / edge);
            col = (petal.0 * shade, petal.1 * shade, petal.2 * shade);
        }
    }
    col
}

fn fireworks(nx: f32, ny: f32, aspect: f32, v: u32) -> (f32, f32, f32) {
    let mut col = lerp_rgb((0.01, 0.02, 0.07), (0.10, 0.07, 0.18), ny);
    let colours = [
        (1.0, 0.25, 0.25),
        (1.0, 0.85, 0.30),
        (0.40, 0.70, 1.0),
        (0.75, 0.40, 1.0),
        (0.40, 1.0, 0.55),
        (1.0, 1.0, 1.0),
    ];
    let bursts = if v == 1 { 5 } else { 3 };
    for k in 0..bursts {
        let cx = 0.15 + 0.70 * hash2(v * 53 + k, 21);
        let cy = 0.15 + 0.35 * hash2(v * 53 + k, 22);
        let radius = 0.13 + 0.10 * hash2(v * 53 + k, 23);
        let c = colours[((v + k) as usize) % colours.len()];
        let dx = (nx - cx) * aspect;
        let dy = ny - cy + (dx * dx) * 0.6; // a little droop
        let dist = (dx * dx + dy * dy).sqrt();
        if dist < radius {
            let rays = 28.0;
            let a = (dy.atan2(dx) / std::f32::consts::TAU + 0.5) * rays;
            let off = (a.fract() - 0.5).abs();
            let width = 0.06 + 0.10 * (1.0 - dist / radius);
            let ray = (1.0 - off / width).max(0.0);
            let fade = (dist / radius).powf(0.6);
            col = add_rgb(col, c, ray * fade * 1.4);
            col = add_rgb(col, c, (1.0 - dist / radius).powi(3) * 0.25);
        }
    }
    // Rooftops along the bottom.
    let ix = (nx * 22.0) as u32;
    if ny > 0.90 - 0.07 * hash2(ix, 7) {
        col = (0.02, 0.02, 0.04);
    }
    col
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t.clamp(0.0, 1.0)
}

fn lerp_rgb(a: (f32, f32, f32), b: (f32, f32, f32), t: f32) -> (f32, f32, f32) {
    (lerp(a.0, b.0, t), lerp(a.1, b.1, t), lerp(a.2, b.2, t))
}

fn sample_alpine_sunrise(nx: f32, ny: f32) -> (f32, f32, f32) {
    let sky = lerp_rgb((0.18, 0.28, 0.48), (0.96, 0.66, 0.44), (ny * 1.45).min(1.0));
    let sun_dist = ((nx - 0.68).powi(2) * 1.8 + (ny - 0.34).powi(2)).sqrt();
    let sun_glow = (1.0 - sun_dist * 3.8).max(0.0).powi(2);
    let mut col = lerp_rgb(sky, (1.0, 0.94, 0.78), sun_glow * 0.9);

    let ridge1 = 0.56 - 0.14 * (nx * 4.2).sin().abs() - 0.06 * (nx * 11.0 + 0.8).sin();
    let ridge2 = 0.68 - 0.11 * (nx * 3.1 + 1.2).cos().abs() - 0.04 * (nx * 9.0).sin();
    let ridge3 = 0.80 - 0.07 * (nx * 5.0 + 2.0).sin();

    if ny > ridge3 {
        col = lerp_rgb((0.12, 0.18, 0.24), (0.08, 0.12, 0.16), (ny - ridge3) * 4.0);
    } else if ny > ridge2 {
        col = lerp_rgb((0.23, 0.31, 0.42), (0.16, 0.22, 0.31), (ny - ridge2) * 3.5);
    } else if ny > ridge1 {
        col = lerp_rgb((0.46, 0.48, 0.58), (0.31, 0.36, 0.47), (ny - ridge1) * 3.0);
    }
    col
}

fn sample_coastal_horizon(nx: f32, ny: f32) -> (f32, f32, f32) {
    let horizon = 0.54;
    if ny < horizon {
        let t = ny / horizon;
        let sky = lerp_rgb((0.24, 0.55, 0.78), (0.82, 0.91, 0.95), t);
        let cloud = ((nx * 9.0).sin() * (ny * 14.0).cos()).max(0.0);
        lerp_rgb(sky, (0.97, 0.98, 1.0), cloud * 0.22 * (1.0 - t * 0.5))
    } else {
        let t = (ny - horizon) / (1.0 - horizon);
        let sea = lerp_rgb((0.12, 0.42, 0.56), (0.07, 0.24, 0.36), t);
        let ripple = ((nx * 28.0 + ny * 60.0).sin() * 0.5 + 0.5).powi(4);
        if ny > 0.84 + 0.03 * (nx * 7.0).sin() {
            lerp_rgb((0.84, 0.77, 0.64), (0.72, 0.64, 0.50), (ny - 0.84) * 6.0)
        } else {
            lerp_rgb(sea, (0.65, 0.86, 0.92), ripple * 0.18 * (1.0 - t * 0.5))
        }
    }
}

fn sample_desert_dunes(nx: f32, ny: f32) -> (f32, f32, f32) {
    let sky = lerp_rgb((0.22, 0.45, 0.72), (0.92, 0.79, 0.62), (ny * 1.7).min(1.0));
    let d1 = 0.52 + 0.08 * (nx * 3.5 + 0.5).sin();
    let d2 = 0.66 + 0.07 * (nx * 4.8 + 2.3).sin();
    let d3 = 0.80 + 0.06 * (nx * 6.0 + 4.1).sin();
    if ny > d3 {
        let shade = 0.5 + 0.5 * (nx * 6.0 + 4.1).cos();
        lerp_rgb((0.68, 0.38, 0.19), (0.86, 0.56, 0.30), shade)
    } else if ny > d2 {
        let shade = 0.5 + 0.5 * (nx * 4.8 + 2.3).cos();
        lerp_rgb((0.76, 0.48, 0.26), (0.91, 0.66, 0.39), shade)
    } else if ny > d1 {
        lerp_rgb((0.84, 0.61, 0.39), (0.75, 0.51, 0.31), (ny - d1) * 4.0)
    } else {
        sky
    }
}

fn sample_evening_fjord(nx: f32, ny: f32) -> (f32, f32, f32) {
    let horizon = 0.56;
    let mut col = if ny < horizon {
        let t = ny / horizon;
        let base = lerp_rgb((0.08, 0.14, 0.24), (0.28, 0.46, 0.58), t);
        let aurora = ((nx * 5.0 + ny * 3.0).sin() * 0.5 + 0.5).powi(3) * (1.0 - t);
        lerp_rgb(base, (0.32, 0.85, 0.66), aurora * 0.45)
    } else {
        let t = (ny - horizon) / (1.0 - horizon);
        let water = lerp_rgb((0.18, 0.31, 0.42), (0.06, 0.11, 0.18), t);
        let glint = ((nx * 24.0).sin() * (ny * 80.0).cos()).abs();
        lerp_rgb(water, (0.35, 0.72, 0.64), glint * 0.14 * (1.0 - t))
    };

    let left_cliff = 0.32 + 0.42 * nx + 0.04 * (nx * 18.0).sin();
    let right_cliff = 0.36 + 0.46 * (1.0 - nx) + 0.03 * (nx * 15.0).cos();
    if ny < horizon && (ny > left_cliff || ny > right_cliff) {
        col = (0.09, 0.13, 0.19);
    }
    col
}

fn sample_atrium_geometry(nx: f32, ny: f32) -> (f32, f32, f32) {
    let base = lerp_rgb((0.91, 0.90, 0.88), (0.75, 0.78, 0.82), ny);
    let gx = (nx * 8.0).fract();
    let gy = (ny * 5.0).fract();
    if gx < 0.045 || gy < 0.055 {
        return (0.20, 0.24, 0.29);
    }
    let diag = ((nx * 1.15 - ny * 0.85) + 0.4).clamp(0.0, 1.0);
    if (nx - 0.5).abs() < 0.24 && (ny - 0.5).abs() < 0.28 {
        lerp_rgb((0.15, 0.39, 0.55), (0.38, 0.65, 0.78), diag)
    } else {
        lerp_rgb(base, (0.98, 0.95, 0.90), diag * 0.35)
    }
}

fn sample_glass_pavilion(nx: f32, ny: f32) -> (f32, f32, f32) {
    let bg = lerp_rgb((0.16, 0.22, 0.28), (0.86, 0.89, 0.92), 1.0 - ny);
    let pane_x = (nx * 6.0).floor() as i32;
    let pane_y = (ny * 4.0).floor() as i32;
    let fx = (nx * 6.0).fract();
    let fy = (ny * 4.0).fract();
    if fx < 0.03 || fy < 0.04 {
        return (0.14, 0.16, 0.18);
    }
    let checker = ((pane_x + pane_y) % 2) as f32;
    let glass = lerp_rgb(
        (0.28, 0.52, 0.66),
        (0.58, 0.76, 0.84),
        checker * 0.5 + fx * 0.35,
    );
    lerp_rgb(bg, glass, 0.65)
}

fn sample_warm_spectrum(nx: f32, ny: f32) -> (f32, f32, f32) {
    let band = (nx * 5.0).floor() as i32;
    let palette = [
        (0.76, 0.28, 0.23),
        (0.88, 0.49, 0.25),
        (0.93, 0.73, 0.34),
        (0.87, 0.82, 0.68),
        (0.39, 0.29, 0.26),
    ];
    let c = palette[(band.clamp(0, 4)) as usize];
    let vignette = 1.0 - ((ny - 0.5).powi(2) * 0.55);
    (c.0 * vignette, c.1 * vignette, c.2 * vignette)
}

fn sample_nordic_palette(nx: f32, ny: f32) -> (f32, f32, f32) {
    let cx = nx - 0.5;
    let cy = ny - 0.5;
    let r = (cx * cx + cy * cy).sqrt();
    let bg = lerp_rgb((0.92, 0.91, 0.88), (0.82, 0.84, 0.86), ny);
    if r < 0.22 {
        (0.15, 0.39, 0.55)
    } else if r < 0.34 {
        (0.51, 0.65, 0.74)
    } else if r < 0.42 {
        (0.84, 0.78, 0.69)
    } else {
        bg
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_table_is_consistent() {
        let mut keys = std::collections::HashSet::new();
        for (id, s) in SAMPLES.iter().enumerate() {
            assert!(keys.insert(s.key()), "duplicate sample key {}", s.key());
            assert!(s.rating <= 5);
            let img = render_sample_image(id, 64);
            let (w, h) = s.dimensions();
            assert_eq!(img.width() > img.height(), w > h, "{} orientation", s.file);
        }
        // The first eight keep the keys they had before the gallery grew, so albums and
        // anything else that remembers a sample photo still find it.
        let first: Vec<String> = SAMPLES[..8].iter().map(|s| s.key()).collect();
        assert_eq!(first[0], "sample://Landscapes/Alpine_Sunrise.png");
        assert_eq!(first[7], "sample://Color Studies/Nordic_Palette.png");
        // Exactly one lighthouse shot is tagged, so +All has something to copy.
        let tagged = SAMPLES
            .iter()
            .filter(|s| s.folder == LIGHTHOUSE && !s.tags.is_empty())
            .count();
        assert_eq!(tagged, 1);
        assert!(SAMPLES.iter().any(|s| s.sideways));
    }

    #[test]
    fn presets_seed_once_and_reset_restores_them() {
        let photos = crate::scanner::build_sample_photos();
        let mut store = crate::tags::TagStore::with_registry_path(false, None);
        store.seed_sample_gallery_defaults(&photos);
        let first = &photos[0];
        assert_eq!(store.rating_and_flag(first), (5, PhotoFlag::Picked));
        assert_eq!(store.caption_for_photo(first), "First light on the ridge");

        // The user changes a sample photo; a rescan (seeding again) must keep the change.
        assert!(store.set_rating_and_flag(first, Some(1), Some(PhotoFlag::Rejected)));
        assert!(store.set_caption(first, "Mine now"));
        assert!(store.set_rotation(first, 1));
        store.seed_sample_gallery_defaults(&photos);
        assert_eq!(store.rating_and_flag(first), (1, PhotoFlag::Rejected));

        store.reset_sample_gallery(&photos);
        assert_eq!(store.rating_and_flag(first), (5, PhotoFlag::Picked));
        assert_eq!(store.caption_for_photo(first), "First light on the ridge");
        assert_eq!(store.rotation_for_photo(first), 0);
        assert!(store.saved_rotations().is_empty());
    }

    #[test]
    fn dates_convert_to_unix_seconds() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(days_from_civil(2024, 7, 1), 19_905);
        // Shown in local time exactly as written in the table.
        let fireworks = SAMPLES.iter().find(|s| s.file == "Fireworks_02.jpg").unwrap();
        let photo = crate::scanner::build_sample_photos()
            .into_iter()
            .find(|p| p.filename == fireworks.file)
            .unwrap();
        assert_eq!(photo.display_date(), "2024-07-01 22:33");
    }

    /// Writes every sample photo into one contact sheet for a visual check:
    /// `cargo test --release sample_contact_sheet -- --ignored`, then open
    /// `piccraft_sample_contact_sheet.png` in the system temp folder.
    #[test]
    #[ignore]
    fn sample_contact_sheet() {
        let cell = 320u32;
        let cols = 6u32;
        let rows = (SAMPLES.len() as u32).div_ceil(cols);
        let mut sheet = RgbaImage::from_pixel(cols * cell, rows * cell, Rgba([30, 30, 30, 255]));
        for id in 0..SAMPLES.len() {
            let img = render_sample_image(id, cell - 10);
            let x = (id as u32 % cols) * cell + (cell - img.width()) / 2;
            let y = (id as u32 / cols) * cell + (cell - img.height()) / 2;
            imageops::overlay(&mut sheet, &img, i64::from(x), i64::from(y));
        }
        let out = std::env::temp_dir().join("piccraft_sample_contact_sheet.png");
        sheet.save(&out).unwrap();
        println!("{}", out.display());
    }
}
