//! The words on an Instant frame, in fonts that are already on the computer. PicCraft doesn't
//! include or copy any of them.

use crate::photo_edit::Caption;
use egui::{Color32, FontData, FontDefinitions, FontFamily, FontId, Pos2, Rect, Vec2};
use std::path::PathBuf;
use std::sync::OnceLock;

/// Always there: PicCraft's own font.
const BUILT_IN: &str = "Plain";

#[cfg(windows)]
const FONTS: &[(&str, &str)] = &[
    ("Segoe Print", "segoepr.ttf"), ("Segoe Script", "segoesc.ttf"), ("Ink Free", "Inkfree.ttf"),
    ("Bradley Hand", "BRADHITC.TTF"), ("Comic Sans", "comic.ttf"), ("Gabriola", "Gabriola.ttf"),
    ("Georgia", "georgia.ttf"), ("Times New Roman", "times.ttf"), ("Palatino", "pala.ttf"),
    ("Arial", "arial.ttf"), ("Verdana", "verdana.ttf"), ("Impact", "impact.ttf"), ("Courier New", "cour.ttf"),
];
#[cfg(not(windows))]
const FONTS: &[(&str, &str)] = &[
    ("Bradley Hand", "Supplemental/Bradley Hand Bold.ttf"), ("Noteworthy", "Noteworthy.ttc"),
    ("Marker Felt", "MarkerFelt.ttc"), ("Brush Script", "Supplemental/Brush Script.ttf"),
    ("Comic Sans", "Supplemental/Comic Sans MS.ttf"), ("Georgia", "Supplemental/Georgia.ttf"),
    ("Times New Roman", "Supplemental/Times New Roman.ttf"), ("Arial", "Supplemental/Arial.ttf"),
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

/// Draws the lines in the middle of `area`, smaller than asked if they wouldn't fit.
pub fn draw(ctx: &egui::Context, painter: &egui::Painter, area: Rect, caption: &Caption) {
    let lines: Vec<&str> = caption.lines.iter().map(|l| l.trim()).collect();
    let used = if !lines[1].is_empty() { 2 } else { usize::from(!lines[0].is_empty()) };
    if used == 0 || !area.is_positive() { return; }
    let family = family(ctx, &caption.font);
    let color = Color32::from_rgb(caption.color[0], caption.color[1], caption.color[2]);
    // Laid out at one of a few sizes and then scaled: letters as large as a zoomed-in frame needs
    // would not fit in egui's picture of all letters.
    let wanted = area.height() * (0.12 + 0.38 * caption.size);
    let laid_at = [16.0, 32.0, 64.0, 128.0].into_iter().find(|s| *s >= wanted).unwrap_or(128.0);
    let rows: Vec<_> = lines[..used].iter()
        .map(|l| painter.layout_no_wrap(l.to_string(), FontId::new(laid_at, family.clone()), color)).collect();
    let wide = rows.iter().map(|r| r.size().x).fold(1.0, f32::max);
    let high: f32 = rows.iter().map(|r| r.size().y).sum::<f32>().max(1.0);
    let scale = (wanted / laid_at).min(area.width() / wide).min(area.height() * 0.94 / high);
    let mut y = area.center().y - high * scale / 2.0;
    for row in rows {
        let size: Vec2 = row.size() * scale;
        let mut shape = egui::Shape::galley(Pos2::ZERO, row, color);
        shape.transform(egui::emath::TSTransform::new(Vec2::new(area.center().x - size.x / 2.0, y), scale));
        painter.add(shape);
        y += size.y;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
                        draw(ctx, &painter, area, &caption);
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
}
