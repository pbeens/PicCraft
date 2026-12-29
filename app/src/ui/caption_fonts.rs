//! The words on an Instant or Showcase frame, in fonts that are already on the computer. PicCraft doesn't
//! include or copy any of them.

use crate::photo_edit::{Caption, Frame, FrameStyle, Pixels};
use egui::{Color32, FontData, FontDefinitions, FontFamily, FontId, Pos2, Rect};
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

/// Always there: PicCraft's own font.
const BUILT_IN: &str = "Plain";

#[cfg(windows)]
const FONTS: &[(&str, &str)] = &[
    ("Segoe Print", "segoepr.ttf"), ("Segoe Script", "segoesc.ttf"), ("Ink Free", "Inkfree.ttf"),
    ("Bradley Hand", "BRADHITC.TTF"), ("Comic Sans", "comic.ttf"), ("Gabriola", "Gabriola.ttf"),
    ("Georgia", "georgia.ttf"), ("Times New Roman", "times.ttf"), ("Palatino", "pala.ttf"),
    ("Segoe UI", "segoeui.ttf"), ("Arial", "arial.ttf"), ("Verdana", "verdana.ttf"), ("Impact", "impact.ttf"), ("Courier New", "cour.ttf"),
];
#[cfg(not(windows))]
const FONTS: &[(&str, &str)] = &[
    ("Bradley Hand", "Supplemental/Bradley Hand Bold.ttf"), ("Noteworthy", "Noteworthy.ttc"),
    ("Marker Felt", "MarkerFelt.ttc"), ("Brush Script", "Supplemental/Brush Script.ttf"),
    ("Comic Sans", "Supplemental/Comic Sans MS.ttf"), ("Georgia", "Supplemental/Georgia.ttf"),
    ("Times New Roman", "Supplemental/Times New Roman.ttf"), ("Helvetica Neue", "HelveticaNeue.ttc"), ("Arial", "Supplemental/Arial.ttf"),
    ("Verdana", "Supplemental/Verdana.ttf"), ("Impact", "Supplemental/Impact.ttf"),
    ("Courier New", "Supplemental/Courier New.ttf"),
];

fn folder() -> PathBuf {
    #[cfg(windows)]
    return std::env::var_os("WINDIR").map_or_else(|| PathBuf::from("C:\\Windows"), PathBuf::from).join("Fonts");
    #[cfg(not(windows))]
    return PathBuf::from("/System/Library/Fonts");
}

/// The fonts to choose from: those in the list above that this computer has.
pub fn names() -> &'static [&'static str] {
    static NAMES: OnceLock<Vec<&'static str>> = OnceLock::new();
    NAMES.get_or_init(|| {
        let folder = folder();
        FONTS.iter().filter(|(_, file)| folder.join(file).is_file()).map(|(name, _)| *name).chain([BUILT_IN]).collect()
    })
}

/// A plain font for camera settings.
pub fn plain_name() -> &'static str {
    ["Segoe UI", "Helvetica Neue", "Arial"].into_iter().find(|n| names().contains(n)).unwrap_or(BUILT_IN)
}

/// The font to draw with now. One that isn't loaded yet is there from the next frame on.
fn family(ctx: &egui::Context, name: &str) -> FontFamily {
    let wanted = FontFamily::Name(name.into());
    if ctx.fonts(|f| f.families().contains(&wanted)) { return wanted; }
    let Some((_, file)) = FONTS.iter().find(|(n, _)| *n == name) else { return FontFamily::Proportional };
    // One that failed is not read again every frame.
    let tried = egui::Id::new(("caption_font", name));
    if ctx.data(|d| d.get_temp::<bool>(tried)).is_none() {
        ctx.data_mut(|d| d.insert_temp(tried, true));
        let bytes = std::fs::read(folder().join(file)).unwrap_or_default();
        // egui stops the program on a file that isn't a font.
        if [&[0, 1, 0, 0][..], b"true", b"OTTO", b"ttcf"].iter().any(|start| bytes.starts_with(start)) {
            let mut fonts: FontDefinitions = ctx.data(|d| d.get_temp(egui::Id::new("caption_fonts"))).unwrap_or_default();
            fonts.font_data.insert(name.into(), FontData::from_owned(bytes));
            // Letters it lacks come from PicCraft's own font.
            let mut order = vec![name.to_string()];
            order.extend(fonts.families[&FontFamily::Proportional].iter().cloned());
            fonts.families.insert(wanted, order);
            ctx.data_mut(|d| d.insert_temp(egui::Id::new("caption_fonts"), fonts.clone()));
            ctx.set_fonts(fonts);
            ctx.request_repaint();
        }
    }
    FontFamily::Proportional
}

/// From one line of text to the next, as a part of the letters' size. Fonts ask for anything from
/// 1.1 to 1.9, which left handwriting far apart.
const LINE_STEP: f32 = 1.25;

/// A line of text laid out, where its top left corner goes, and how much to enlarge it.
struct Placed {
    row: Arc<egui::Galley>,
    at: Pos2,
    scale: f32,
}

/// Where the words go, and how.
#[derive(Debug, Clone, Copy)]
pub struct Spot {
    area: Rect,
    /// The size of the letters, if they fit.
    letters: f32,
    /// From the top left corner instead of in the middle.
    corner: bool,
}

impl Spot {
    fn middle(area: Rect, size: f32) -> Self {
        Self { area, letters: area.height() * (0.12 + 0.38 * size), corner: false }
    }

    /// The place for the words on a frame. `picture` is all of it, and `inner` is where the photo is,
    /// from 0 to 1. `None` if this frame has no words.
    pub fn on(frame: &Frame, picture: Rect, inner: [f32; 4]) -> Option<Self> {
        let at = |x: f32, y: f32| picture.lerp_inside(egui::Vec2::new(x, y));
        let below = Rect::from_min_max(at(inner[0], inner[3]), at(inner[2], 1.0));
        match frame.style {
            FrameStyle::Border | FrameStyle::Mat => None,
            FrameStyle::Instant => Some(Self::middle(below, frame.caption.size)),
            FrameStyle::Showcase => {
                let photo_height = (inner[3] - inner[1]) * picture.height();
                let letters = crate::photo_edit::showcase_letters(frame.caption.size, below.width().max(photo_height));
                let area = Rect::from_min_max(below.min + egui::Vec2::new(0.0, letters * 0.45), below.max);
                Some(Self { area, letters, corner: true })
            }
        }
    }
}

/// Places the lines, smaller than asked if they wouldn't fit.
fn place(ctx: &egui::Context, painter: &egui::Painter, spot: Spot, caption: &Caption, sizes: &[f32]) -> Vec<Placed> {
    let Spot { area, letters: wanted, corner } = spot;
    let lines: Vec<&str> = caption.lines.iter().map(|l| l.trim()).collect();
    let used = if !lines[1].is_empty() { 2 } else { usize::from(!lines[0].is_empty()) };
    if used == 0 || !area.is_positive() { return Vec::new(); }
    let family = family(ctx, &caption.font);
    let color = Color32::from_rgb(caption.color[0], caption.color[1], caption.color[2]);
    // Laid out at one of a few sizes and then scaled: letters as large as a zoomed-in frame needs
    // would not fit in egui's picture of all letters.
    let laid_at = sizes.iter().copied().find(|s| *s >= wanted).unwrap_or(sizes[sizes.len() - 1]);
    let rows: Vec<_> = lines[..used].iter()
        .map(|l| painter.layout_no_wrap(l.to_string(), FontId::new(laid_at, family.clone()), color)).collect();
    let wide = rows.iter().map(|r| r.size().x).fold(1.0, f32::max);
    // From above the capitals of the first line to below the last, in letter sizes.
    let high = 1.2 + LINE_STEP * (rows.len() - 1) as f32;
    let scale = (wanted / laid_at).min(area.width() / wide).min(area.height() * 0.94 / (high * laid_at));
    let em = laid_at * scale;
    let first = if corner { area.top() + em * 0.87 } else { area.center().y + em * (0.27 - LINE_STEP * (rows.len() - 1) as f32 / 2.0) };
    rows.into_iter().enumerate().map(|(i, row)| {
        // Letters stand on a line at `y` inside the row, wherever the font puts it.
        let stands = row.rows.first().and_then(|r| r.glyphs.first()).map_or(0.0, |g| g.pos.y);
        let left = if corner { area.left() } else { area.center().x - row.size().x * scale / 2.0 };
        let at = Pos2::new(left, first + i as f32 * LINE_STEP * em - stands * scale);
        Placed { row, at, scale }
    }).collect()
}

/// Draws the words on screen.
pub fn draw(ctx: &egui::Context, painter: &egui::Painter, spot: Spot, caption: &Caption) {
    for Placed { row, at, scale } in place(ctx, painter, spot, caption, &[16.0, 32.0, 64.0, 128.0]) {
        let mut shape = egui::Shape::galley(Pos2::ZERO, row, Color32::PLACEHOLDER);
        shape.transform(egui::emath::TSTransform::new(at.to_vec2(), scale));
        painter.add(shape);
    }
}

/// Draws the words into an exported picture, looking as they do on screen. `spot` is in pixels.
pub fn stamp(picture: &mut Pixels, spot: Spot, caption: &Caption) {
    // A window of its own that is never shown, as the letters are needed at the picture's own size.
    let ctx = egui::Context::default();
    let mut words = Vec::new();
    // The font is there from the second frame.
    for _ in 0..2 {
        let input = egui::RawInput { max_texture_side: Some(8192), ..Default::default() };
        let _ = ctx.run(input, |ctx| {
            let painter = ctx.layer_painter(egui::LayerId::background());
            words = place(ctx, &painter, spot, caption, &[32.0, 64.0, 128.0, 256.0, 384.0]);
        });
    }
    let letters = ctx.fonts(|f| f.image());
    let [across, down] = letters.size;
    let color = caption.color.map(|c| f32::from(c) / 255.0);
    let cover = |x: isize, y: isize| {
        if x < 0 || y < 0 || x as usize >= across || y as usize >= down { 0.0 } else { letters.pixels[y as usize * across + x as usize] }
    };
    for Placed { row, at, scale } in words {
        for letter in row.rows.iter().flat_map(|r| &r.glyphs).filter(|g| !g.uv_rect.is_nothing()) {
            let from = at + (letter.pos + letter.uv_rect.offset).to_vec2() * scale;
            let size = letter.uv_rect.size * scale;
            let [u0, v0] = letter.uv_rect.min.map(f32::from);
            let [u1, v1] = letter.uv_rect.max.map(f32::from);
            for y in from.y.floor().max(0.0) as usize..=(from.y + size.y).ceil().max(0.0) as usize {
                for x in from.x.floor().max(0.0) as usize..=(from.x + size.x).ceil().max(0.0) as usize {
                    let u = (x as f32 + 0.5 - from.x) / size.x;
                    let v = (y as f32 + 0.5 - from.y) / size.y;
                    if !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v) { continue; }
                    let (tx, ty) = (u0 + u * (u1 - u0) - 0.5, v0 + v * (v1 - v0) - 0.5);
                    let (fx, fy) = (tx - tx.floor(), ty - ty.floor());
                    let (ix, iy) = (tx.floor() as isize, ty.floor() as isize);
                    let top = cover(ix, iy) * (1.0 - fx) + cover(ix + 1, iy) * fx;
                    let bottom = cover(ix, iy + 1) * (1.0 - fx) + cover(ix + 1, iy + 1) * fx;
                    // The same curve that the window uses, so the strokes are as thick.
                    picture.paint(x, y, color, (top * (1.0 - fy) + bottom * fy).clamp(0.0, 1.0).powf(0.55));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::Vec2;

    /// Every font offered can really be used, at any size, without stopping the program.
    #[test]
    fn every_font_offered_loads_and_draws() {
        let ctx = egui::Context::default();
        for name in names() {
            let caption = Caption { lines: ["Été at the lake".into(), "2026".into()], font: name.to_string(), size: 0.5, color: [0; 3] };
            for height in [0.5, 40.0, 5000.0] {
                for _ in 0..2 {
                    let area = Rect::from_min_size(Pos2::ZERO, Vec2::new(height * 6.0, height));
                    let out = ctx.run(Default::default(), |ctx| {
                        let painter = ctx.layer_painter(egui::LayerId::background());
                        draw(ctx, &painter, Spot::middle(area, caption.size), &caption);
                    });
                    let words = out.shapes.iter().filter(|s| matches!(s.shape, egui::Shape::Text(_))).count();
                    assert_eq!(words, 2);
                    ctx.tessellate(out.shapes, 1.0);
                }
            }
            if *name != BUILT_IN {
                assert!(ctx.fonts(|f| f.families().contains(&FontFamily::Name((*name).into()))), "{name}");
            }
        }
    }

    /// The words reach an exported picture in every font, inside their area, at any size.
    #[test]
    fn every_font_can_be_put_into_an_exported_picture() {
        for name in names() {
            for (w, h) in [(300usize, 60usize), (3000, 500)] {
                let mut picture = Pixels { w, h: h * 2, px: vec![[1.0; 3]; w * h * 2] };
                let caption = Caption { lines: ["Sunny day".into(), "June 2026".into()], font: name.to_string(), size: 0.4, color: [0, 0, 160] };
                stamp(&mut picture, Spot::middle(Rect::from_min_size(Pos2::new(0.0, h as f32), Vec2::new(w as f32, h as f32)), caption.size), &caption);
                let inked = |y: usize| picture.px[y * w..(y + 1) * w].iter().filter(|p| p[0] < 0.5).count();
                assert!((0..h).all(|y| inked(y) == 0), "{name}: above its area");
                let total: usize = (h..h * 2).map(inked).sum();
                assert!(total * 100 > w * h, "{name} {w}: {total}");
                // Both lines are there, one above the other.
                assert!((h..h * 3 / 2).map(inked).sum::<usize>() * 5 > total && (h * 3 / 2..h * 2).map(inked).sum::<usize>() * 5 > total, "{name}");
            }
        }
    }
}
