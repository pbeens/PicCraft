//! Picture collages: where each photo goes, and drawing the finished picture. The window uses the
//! same places for its preview, so what is saved is what was shown.

use crate::export::{encode, picture_for_page, write_new_file, ExportJob};
use image::{Rgb, RgbImage};
use std::path::{Path, PathBuf};

/// More than this many would be specks.
pub const MOST_PHOTOS: usize = 100;
pub const EDGES: [u32; 4] = [2000, 3000, 4500, 6000];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    Rows,
    Grid,
    Feature,
    Scattered,
}

impl Layout {
    pub const ALL: [(Layout, &'static str, &'static str); 4] = [
        (Layout::Rows, "Rows", "Rows of photos in their own shapes, trimmed only a little"),
        (Layout::Grid, "Even Grid", "Every photo the same size, trimmed to fit"),
        (Layout::Feature, "One Large", "The first photo large, with the others beside it"),
        (Layout::Scattered, "Scattered", "Photos with white edges, dropped on a table"),
    ];
}

/// Width over height of the finished picture.
pub const PAGES: [(&str, f32); 7] = [
    ("Square", 1.0), ("4 x 3", 4.0 / 3.0), ("3 x 2", 1.5), ("16 x 9", 16.0 / 9.0),
    ("3 x 4", 0.75), ("2 x 3", 2.0 / 3.0), ("9 x 16", 9.0 / 16.0),
];

#[derive(Debug, Clone, PartialEq)]
pub struct Design {
    pub layout: Layout,
    /// Width over height.
    pub page: f32,
    /// 0 to 1.
    pub spacing: f32,
    pub background: [u8; 3],
    /// Another number scatters the photos another way.
    pub seed: u32,
}

/// Where a photo goes. The page is 1 high and `page` wide.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spot {
    pub center: [f32; 2],
    pub size: [f32; 2],
    /// Radians clockwise.
    pub turn: f32,
    /// The width of a white edge, inside `size`.
    pub edge: f32,
}

/// The part of a photo that is shown, trimmed evenly to the shape of its spot. Left, top, right
/// and bottom, from 0 to 1.
pub fn trimmed(photo: f32, spot: f32) -> [f32; 4] {
    if photo > spot {
        let cut = (1.0 - spot / photo) / 2.0;
        [cut, 0.0, 1.0 - cut, 1.0]
    } else {
        let cut = (1.0 - photo / spot) / 2.0;
        [0.0, cut, 1.0, 1.0 - cut]
    }
}

/// The spot of each photo, given their widths over heights. Later ones lie on top.
pub fn spots(design: &Design, shapes: &[f32]) -> Vec<Spot> {
    let page = design.page;
    let gap = design.spacing * 0.06 * page.min(1.0);
    let whole = [gap, gap, page - gap, 1.0 - gap];
    match design.layout {
        _ if shapes.is_empty() => Vec::new(),
        Layout::Rows => rows(whole, gap, shapes),
        Layout::Grid => grid(whole, gap, shapes),
        Layout::Feature if shapes.len() == 1 => grid(whole, gap, shapes),
        Layout::Feature => {
            let part = match shapes.len() { 2..=4 => 0.68, 5..=9 => 0.62, _ => 0.52 };
            let [x0, y0, x1, y1] = whole;
            let (large, others) = if page >= 1.0 {
                let split = x0 + (x1 - x0) * part;
                ([x0, y0, split - gap / 2.0, y1], [split + gap / 2.0, y0, x1, y1])
            } else {
                let split = y0 + (y1 - y0) * part;
                ([x0, y0, x1, split - gap / 2.0], [x0, split + gap / 2.0, x1, y1])
            };
            let mut out = vec![spot(large)];
            out.extend(grid(others, gap, &shapes[1..]));
            out
        }
        Layout::Scattered => scattered(design, shapes),
    }
}

fn spot([x0, y0, x1, y1]: [f32; 4]) -> Spot {
    Spot { center: [(x0 + x1) / 2.0, (y0 + y1) / 2.0], size: [(x1 - x0).max(1e-3), (y1 - y0).max(1e-3)], turn: 0.0, edge: 0.0 }
}

/// Equal rows, chosen so the photos are trimmed as little as possible.
fn grid([x0, y0, x1, y1]: [f32; 4], gap: f32, shapes: &[f32]) -> Vec<Spot> {
    let n = shapes.len();
    let mut sorted = shapes.to_vec();
    sorted.sort_by(f32::total_cmp);
    let usual = sorted[n / 2];
    let high = |r: usize| (y1 - y0 - gap * (r - 1) as f32) / r as f32;
    let wide = |c: usize| (x1 - x0 - gap * (c - 1) as f32) / c as f32;
    let cost = |r: usize| {
        let c = n.div_ceil(r);
        if high(r) <= 0.0 || wide(c) <= 0.0 { return f32::MAX; }
        (wide(c) / high(r) / usual).ln().abs() + if n % r == 0 { 0.0 } else { 0.25 }
    };
    let rows = (1..=n).min_by(|a, b| cost(*a).total_cmp(&cost(*b))).unwrap_or(1);
    let mut out = Vec::new();
    for r in 0..rows {
        // Rows with one photo fewer have wider ones, so there are no holes.
        let count = n / rows + usize::from(r < n % rows);
        let top = y0 + r as f32 * (high(rows) + gap);
        for c in 0..count {
            let left = x0 + c as f32 * (wide(count) + gap);
            out.push(spot([left, top, left + wide(count), top + high(rows)]));
        }
    }
    out
}

/// Rows as high as their photos need to fill the width, then stretched a little to fill the page.
fn rows([x0, y0, x1, y1]: [f32; 4], gap: f32, shapes: &[f32]) -> Vec<Spot> {
    let n = shapes.len();
    let all: f32 = shapes.iter().sum();
    let split = |count: usize| {
        let mut lines: Vec<Vec<usize>> = Vec::new();
        let (mut line, mut sum) = (Vec::new(), 0.0);
        for (i, shape) in shapes.iter().enumerate() {
            let goal = all * (lines.len() + 1) as f32 / count as f32;
            // A photo goes to the next row when more than half of it is past the goal.
            if !line.is_empty() && lines.len() + 1 < count && sum + shape / 2.0 > goal { lines.push(std::mem::take(&mut line)); }
            line.push(i);
            sum += shape;
        }
        lines.push(line);
        lines
    };
    let heights = |lines: &[Vec<usize>]| -> Vec<f32> {
        lines.iter().map(|line| {
            let across: f32 = line.iter().map(|&i| shapes[i]).sum();
            ((x1 - x0 - gap * (line.len() - 1) as f32) / across).max(1e-3)
        }).collect()
    };
    let room = |lines: usize| (y1 - y0 - gap * (lines - 1) as f32).max(1e-3);
    let best = (1..=n).map(split).min_by(|a, b| {
        let cost = |lines: &[Vec<usize>]| (heights(lines).iter().sum::<f32>() / room(lines.len())).ln().abs();
        cost(a).total_cmp(&cost(b))
    }).unwrap_or_default();
    let natural = heights(&best);
    let stretch = room(best.len()) / natural.iter().sum::<f32>();
    let mut out = Vec::new();
    let mut top = y0;
    for (line, natural) in best.iter().zip(natural) {
        let mut left = x0;
        for &i in line {
            let wide = shapes[i] * natural;
            out.push(spot([left, top, left + wide, top + natural * stretch]));
            left += wide + gap;
        }
        top += natural * stretch + gap;
    }
    out
}

/// -1 to 1, always the same for the same numbers.
fn chance(seed: u32, i: usize, kind: u32) -> f32 {
    let mut v = seed.wrapping_mul(0x9E37_79B1) ^ (i as u32).wrapping_mul(0x85EB_CA77) ^ kind.wrapping_mul(0xC2B2_AE3D);
    v = (v ^ (v >> 15)).wrapping_mul(0x2C1B_3C6D);
    v = (v ^ (v >> 12)).wrapping_mul(0x297A_2D39);
    (v ^ (v >> 15)) as f32 / u32::MAX as f32 * 2.0 - 1.0
}

fn scattered(design: &Design, shapes: &[f32]) -> Vec<Spot> {
    let page = design.page;
    let cells = grid([0.0, 0.0, page, 1.0], 0.0, &vec![1.2; shapes.len()]);
    cells.iter().zip(shapes).enumerate().map(|(i, (cell, shape))| {
        let [w, h] = cell.size;
        // Closer together means larger, and more overlap.
        let area = w * h * (1.55 - 0.95 * design.spacing);
        let mut size = [(area * shape).sqrt(), (area / shape).sqrt()];
        let most = 0.86 * (page / size[0]).min(1.0 / size[1]);
        if most < 1.0 { size = size.map(|v| v * most); }
        let turn = chance(design.seed, i, 1) * 0.2;
        let (sin, cos) = (turn.sin().abs(), turn.cos());
        let half = [(size[0] * cos + size[1] * sin) / 2.0, (size[0] * sin + size[1] * cos) / 2.0];
        let keep = |v: f32, half: f32, full: f32| if half * 2.0 >= full { full / 2.0 } else { v.clamp(half, full - half) };
        let center = [
            keep(cell.center[0] + chance(design.seed, i, 2) * w * 0.2, half[0], page),
            keep(cell.center[1] + chance(design.seed, i, 3) * h * 0.2, half[1], 1.0),
        ];
        Spot { center, size, turn, edge: size[0].min(size[1]) * 0.045 }
    }).collect()
}

/// Draws the collage at full size, one photo at a time. `shapes` are those the preview used, so the
/// places are the same. Returns the picture and the photos that couldn't be read.
pub fn draw(design: &Design, jobs: &[ExportJob], shapes: &[f32], edge: u32, mut progress: impl FnMut(usize)) -> (RgbImage, Vec<(String, String)>) {
    let tall = if design.page >= 1.0 { edge as f32 / design.page } else { edge as f32 };
    let (w, h) = (((tall * design.page).round() as u32).max(1), (tall.round() as u32).max(1));
    let mut out = RgbImage::from_pixel(w, h, Rgb(design.background));
    let mut failed = Vec::new();
    for (i, (spot, job)) in spots(design, shapes).iter().zip(jobs).enumerate() {
        let inner = spot.size.map(|v| (v - 2.0 * spot.edge) * tall);
        // Large enough that the part shown fills its spot.
        let cut = trimmed(shapes[i], inner[0] / inner[1]);
        let need = (inner[0] / (cut[2] - cut[0])).max(inner[1] / (cut[3] - cut[1])).ceil() as u32;
        match picture_for_page(job, need.max(1)) {
            Ok((picture, icc)) => {
                let picture = crate::color_profile::to_srgb(picture, icc.as_deref());
                let picture = crate::disk_cache::flatten_onto_light_background(&picture);
                put(&mut out, &picture, spot, tall);
            }
            Err(reason) => failed.push((job.path.file_name().unwrap_or_default().to_string_lossy().into_owned(), reason)),
        }
        progress(i + 1);
    }
    (out, failed)
}

fn put(out: &mut RgbImage, picture: &RgbImage, spot: &Spot, tall: f32) {
    let (pw, ph) = (picture.width() as f32, picture.height() as f32);
    let [cx, cy] = spot.center.map(|v| v * tall);
    let half = spot.size.map(|v| v * tall / 2.0);
    let edge = spot.edge * tall;
    if spot.turn == 0.0 && edge == 0.0 {
        // On whole pixels, so neighbours meet without a line between them.
        let [x0, x1] = [cx - half[0], cx + half[0]].map(|v| v.round().clamp(0.0, out.width() as f32) as u32);
        let [y0, y1] = [cy - half[1], cy + half[1]].map(|v| v.round().clamp(0.0, out.height() as f32) as u32);
        let (w, h) = ((x1 - x0).max(1), (y1 - y0).max(1));
        let cut = trimmed(pw / ph, w as f32 / h as f32);
        let part = image::imageops::crop_imm(picture, (cut[0] * pw) as u32, (cut[1] * ph) as u32,
            (((cut[2] - cut[0]) * pw).round() as u32).max(1), (((cut[3] - cut[1]) * ph).round() as u32).max(1)).to_image();
        let part = image::imageops::resize(&part, w, h, image::imageops::FilterType::Lanczos3);
        image::imageops::replace(out, &part, i64::from(x0), i64::from(y0));
        return;
    }
    let inner = half.map(|v| (v - edge).max(0.5));
    let cut = trimmed(pw / ph, inner[0] / inner[1]);
    let (iw, ih) = ((inner[0] * 2.0).round().max(1.0) as u32, (inner[1] * 2.0).round().max(1.0) as u32);
    let part = image::imageops::crop_imm(picture, (cut[0] * pw) as u32, (cut[1] * ph) as u32,
        (((cut[2] - cut[0]) * pw).round() as u32).max(1), (((cut[3] - cut[1]) * ph).round() as u32).max(1)).to_image();
    let part = image::imageops::resize(&part, iw, ih, image::imageops::FilterType::Lanczos3);

    let (sin, cos) = spot.turn.sin_cos();
    let soft = half[0].min(half[1]) * SHADOW;
    let reach = (half[0].hypot(half[1]) + soft * 2.0).ceil();
    let across = (cx - reach).max(0.0) as u32..((cx + reach).max(0.0) as u32 + 1).min(out.width());
    for y in (cy - reach).max(0.0) as u32..((cy + reach).max(0.0) as u32 + 1).min(out.height()) {
        for x in across.clone() {
            let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
            // How far outside the photo's rectangle a point is.
            let beyond = |dx: f32, dy: f32| {
                let (u, v) = (dx * cos + dy * sin, dy * cos - dx * sin);
                ((u.abs() - half[0]).max(v.abs() - half[1]), u, v)
            };
            let (outside, u, v) = beyond(dx, dy);
            let pixel = out.get_pixel_mut(x, y);
            let mut blend = |color: [f32; 3], amount: f32| {
                for (p, c) in pixel.0.iter_mut().zip(color) { *p = (f32::from(*p) * (1.0 - amount) + c * amount + 0.5) as u8; }
            };
            let covered = (0.5 - outside).clamp(0.0, 1.0);
            if covered < 1.0 {
                let shade = 1.0 - ((beyond(dx - soft * 0.4, dy - soft * 0.6).0 + soft * 0.5) / (soft * 1.5)).clamp(0.0, 1.0);
                blend([0.0; 3], 0.38 * shade * shade);
            }
            if covered <= 0.0 { continue; }
            blend([252.0, 251.0, 248.0], covered);
            let on_photo = (0.5 + (inner[0] - u.abs()).min(inner[1] - v.abs())).clamp(0.0, 1.0);
            if on_photo > 0.0 {
                let (px, py) = ((u + inner[0]).clamp(0.5, iw as f32 - 0.5), (v + inner[1]).clamp(0.5, ih as f32 - 0.5));
                if let Some(Rgb(color)) = image::imageops::interpolate_bilinear(&part, px - 0.5, py - 0.5) {
                    blend(color.map(f32::from), on_photo * covered);
                }
            }
        }
    }
}

/// How soft the shadow of a scattered photo is, as a part of half its short side.
pub const SHADOW: f32 = 0.09;

/// Saves the finished picture. A file that is already there is kept, and this one gets a number.
pub fn save(picture: RgbImage, path: &Path) -> Result<PathBuf, String> {
    let folder = path.parent().ok_or("Choose a folder first")?;
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let png = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("png"));
    let bytes = encode(&image::DynamicImage::ImageRgb8(picture), png, 93, None, None)?;
    write_new_file(folder, &stem, if png { "png" } else { "jpg" }, &bytes).map_err(|e| format!("Could not save the collage: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn design(layout: Layout, page: f32, spacing: f32) -> Design {
        Design { layout, page, spacing, background: [10, 20, 30], seed: 7 }
    }

    const SHAPES: [f32; 9] = [1.5, 0.667, 1.333, 1.777, 0.75, 1.0, 1.5, 1.5, 3.0];

    #[test]
    fn every_layout_gives_each_photo_a_place_on_the_page() {
        for (layout, ..) in Layout::ALL {
            for (_, page) in PAGES {
                for spacing in [0.0, 0.3, 1.0] {
                    for n in [1, 2, 3, 5, 8, 27, MOST_PHOTOS] {
                        let shapes: Vec<f32> = SHAPES.iter().copied().cycle().take(n).collect();
                        let spots = spots(&design(layout, page, spacing), &shapes);
                        assert_eq!(spots.len(), n);
                        for s in &spots {
                            let (sin, cos) = (s.turn.sin().abs(), s.turn.cos());
                            let half = [(s.size[0] * cos + s.size[1] * sin) / 2.0, (s.size[0] * sin + s.size[1] * cos) / 2.0];
                            let what = format!("{layout:?} {page} {spacing} {n} {s:?}");
                            assert!(s.size.iter().all(|v| *v > 0.002) && s.edge * 2.0 < s.size[0].min(s.size[1]), "{what}");
                            assert!(s.center[0] - half[0] > -0.03 && s.center[0] + half[0] < page + 0.03, "{what}");
                            assert!(s.center[1] - half[1] > -0.03 && s.center[1] + half[1] < 1.03, "{what}");
                        }
                        if layout == Layout::Scattered { continue; }
                        // They fill the page without lying on each other.
                        let area: f32 = spots.iter().map(|s| s.size[0] * s.size[1]).sum();
                        if spacing == 0.0 { assert!((area / page - 1.0).abs() < 0.01, "{layout:?} {page} {n}: {area}"); }
                        for (i, a) in spots.iter().enumerate() {
                            for b in &spots[i + 1..] {
                                let apart = (0..2).any(|k| (a.center[k] - b.center[k]).abs() > (a.size[k] + b.size[k]) / 2.0 - 1e-4);
                                assert!(apart, "{layout:?} {page} {n}: {a:?} {b:?}");
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn rows_hardly_trim_and_the_first_photo_is_the_large_one() {
        for n in 6..20 {
            let shapes: Vec<f32> = SHAPES[..8].iter().copied().cycle().take(n).collect();
            for (s, shape) in spots(&design(Layout::Rows, 1.5, 0.2), &shapes).iter().zip(&shapes) {
                let cut = trimmed(*shape, s.size[0] / s.size[1]);
                assert!((cut[2] - cut[0]) * (cut[3] - cut[1]) > 0.7, "{n}: {cut:?}");
            }
            let large = spots(&design(Layout::Feature, 1.5, 0.2), &shapes);
            assert!(large[1..].iter().all(|s| s.size[0] * s.size[1] * 2.0 < large[0].size[0] * large[0].size[1]));
        }
        assert_eq!(trimmed(2.0, 1.0), [0.25, 0.0, 0.75, 1.0]);
        // Another number scatters differently, and the same one doesn't.
        let a = design(Layout::Scattered, 1.5, 0.3);
        assert_eq!(spots(&a, &SHAPES), spots(&a, &SHAPES));
        assert_ne!(spots(&a, &SHAPES), spots(&Design { seed: 8, ..a.clone() }, &SHAPES));
    }

    #[test]
    fn the_saved_collage_has_each_photo_in_its_place_and_replaces_nothing() {
        let dir = std::env::temp_dir().join(format!("piccraft_collage_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let colors = [[220u8, 30, 30], [30, 200, 30], [30, 30, 220]];
        let mut jobs: Vec<ExportJob> = colors.iter().enumerate().map(|(i, color)| {
            let path = dir.join(format!("{i}.png"));
            RgbImage::from_pixel(600, 400, Rgb(*color)).save(&path).unwrap();
            ExportJob { path, rotation: 0, data: Default::default(), imported: vec![], remove_location: false, camera_previews: Default::default(), version: None, edits: None, original: None }
        }).collect();
        for (layout, ..) in Layout::ALL {
            let design = design(layout, 1.5, 0.4);
            let mut steps = 0;
            let (picture, failed) = draw(&design, &jobs, &[1.5; 3], 900, |_| steps += 1);
            assert_eq!((picture.dimensions(), failed.len(), steps), ((900, 600), 0, 3));
            // The last one is on top of any it overlaps.
            let last = spots(&design, &[1.5; 3])[2];
            let at = last.center.map(|v| (v * 600.0) as u32);
            assert!(picture.get_pixel(at[0], at[1]).0.iter().zip(colors[2]).all(|(a, b)| a.abs_diff(b) < 4), "{layout:?}");
            if layout != Layout::Scattered { assert_eq!(picture.get_pixel(1, 1).0, [10, 20, 30]); }
        }
        // One that can't be read leaves its place empty.
        std::fs::write(&jobs[1].path, b"no").unwrap();
        let (picture, failed) = draw(&design(Layout::Grid, 1.5, 0.0), &jobs, &[1.5; 3], 300, |_| {});
        assert_eq!(failed[0].0, "1.png");
        jobs.clear();
        let first = save(picture.clone(), &dir.join("Collage.jpg")).unwrap();
        let bytes = std::fs::read(&first).unwrap();
        assert_eq!(save(picture.clone(), &first).unwrap().file_name().unwrap(), "Collage (1).jpg");
        assert_eq!(std::fs::read(&first).unwrap(), bytes);
        let png = save(picture, &dir.join("c.PNG")).unwrap();
        assert_eq!(image::image_dimensions(png).unwrap(), (300, 200));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
