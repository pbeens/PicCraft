//! Noise Reduction and Color Noise, done by the same shared library as LightCraft's sliders.
//!
//! Noise is as fine as the original's pixels, so a smaller copy has less of it. `scale` says how
//! many pixels a picture has for each of the original's, and the work is made to match.

use crate::photo_edit::{Pixels, Tuning};
use craft_develop::nrc_joint::{noise_of_tiles, tiles, JointNoise};
use craft_develop::raster::Rgb32f;
use craft_develop_model::DevelopSettings;

/// Rows done at a time, so that a large photo doesn't need several times its size in memory.
const STRIP: usize = 1536;
/// How far around a pixel can matter to it, at full size.
const REACH: usize = 192;

/// From sRGB's red, green and blue to the wider ones the library works in, and back.
const TO_WIDE: [[f32; 3]; 3] = [[0.627_404, 0.329_283, 0.043_313], [0.069_097, 0.919_54, 0.011_362], [0.016_391, 0.088_013, 0.895_595]];
const FROM_WIDE: [[f32; 3]; 3] = [[1.660_491, -0.587_641, -0.072_85], [-0.124_55, 1.132_9, -0.008_349], [-0.018_151, -0.100_579, 1.118_73]];

fn times(m: &[[f32; 3]; 3], v: [f32; 3]) -> [f32; 3] {
    [0, 1, 2].map(|i| m[i][0] * v[0] + m[i][1] * v[1] + m[i][2] * v[2])
}

fn to_light(p: [f32; 3]) -> [f32; 3] {
    times(&TO_WIDE, p.map(|v| if v <= 0.040_45 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }))
}

fn from_light(p: [f32; 3]) -> [f32; 3] {
    times(&FROM_WIDE, p).map(|v| {
        let v = v.clamp(0.0, 1.0);
        if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }
    })
}

pub fn in_use(tune: &Tuning) -> bool {
    tune.noise > 0.0 || tune.color_noise > 0.0
}

/// Part of a picture, as amounts of light.
fn part(img: &Pixels, x: usize, y: usize, w: usize, h: usize) -> Rgb32f {
    let mut out = Rgb32f::new(w, h);
    crate::photo_edit::each_row(&mut out.data, w, |row, line| {
        let from = (y + row) * img.w + x;
        for (out, p) in line.iter_mut().zip(&img.px[from..from + w]) { *out = to_light(*p); }
    });
    out
}

/// How noisy the colours of the whole picture are, so that every part of it is treated alike.
pub fn measure(img: &Pixels) -> JointNoise {
    let parts: Vec<Rgb32f> = tiles(img.w, img.h).iter().map(|t| part(img, t.x, t.y, t.w, t.h)).collect();
    noise_of_tiles(&parts)
}

/// The same for a picture this size that `cut` gives the parts of (from where, and how large), so
/// that all of it is never needed at once.
pub fn measure_parts([w, h]: [usize; 2], cut: impl Fn([usize; 2], [usize; 2]) -> Pixels) -> JointNoise {
    let parts: Vec<Rgb32f> = tiles(w, h).iter().map(|t| part(&cut([t.x, t.y], [t.w, t.h]), 0, 0, t.w, t.h)).collect();
    noise_of_tiles(&parts)
}

/// `noise` with more of the colour differences counted as noise, the higher the slider.
///
/// The library measures noise between pixels up to 4 apart. In a JPEG, the camera has already
/// smoothed the colours into blotches wider than that, so it finds too little, takes the blotches
/// for real colour and keeps them at any amount. Brightness keeps its own measure: raising that
/// too lets colours run over edges. In a smaller copy the blotches are smaller too, and mostly measured.
fn blotches_too(noise: &JointNoise, amount: f32, scale: f32) -> JointNoise {
    let mut noise = *noise;
    let more = 1.0 + 8.0 * amount * scale.clamp(0.0, 1.0).powi(2);
    for i in [1, 2] {
        noise.model.alpha[i] *= more;
        noise.model.beta[i] *= more;
    }
    noise
}

/// The picture with less noise. `noise` is `measure` of the picture this one was cut from.
pub fn reduce(img: &Pixels, tune: &Tuning, scale: f32, noise: Option<&JointNoise>) -> Pixels {
    reduce_own(img.clone(), tune, scale, noise)
}

/// The same, done in the picture itself. A full-size photo is 12 bytes a pixel here.
pub fn reduce_own(mut img: Pixels, tune: &Tuning, scale: f32, noise: Option<&JointNoise>) -> Pixels {
    if !in_use(tune) || img.w == 0 || img.h == 0 { return img; }
    let mut settings = DevelopSettings::default();
    settings.detail.nr_luminance = f64::from(tune.noise * 100.0);
    settings.detail.nr_color = f64::from(tune.color_noise * 100.0);
    let measured = if noise.is_none() && tune.color_noise > 0.0 { Some(measure(&img)) } else { None };
    let noise = noise.or(measured.as_ref()).map(|n| blotches_too(n, tune.color_noise, scale));
    // The rows above the strip as they were, since the picture there is already done.
    let mut above = Pixels { w: img.w, h: 0, px: Vec::new() };
    for top in (0..img.h).step_by(STRIP) {
        let bottom = (top + STRIP).min(img.h);
        let (from, to) = (top.saturating_sub(REACH), (bottom + REACH).min(img.h));
        let mut strip = part(&img, 0, top, img.w, to - top);
        if above.h > 0 {
            let mut both = part(&above, 0, 0, img.w, above.h);
            both.data.extend_from_slice(&strip.data);
            both.height += strip.height;
            strip = both;
        }
        let keep = bottom.saturating_sub(REACH);
        above = Pixels { w: img.w, h: bottom - keep, px: img.px[keep * img.w..bottom * img.w].to_vec() };
        craft_develop::local::denoise(&mut strip, &settings, scale, noise.as_ref());
        crate::photo_edit::each_row(&mut strip.data, img.w, |_, row| for p in row { *p = from_light(*p); });
        img.px[top * img.w..bottom * img.w].copy_from_slice(&strip.data[(top - from) * img.w..(bottom - from) * img.w]);
    }
    img
}

#[cfg(test)]
mod tests {
    use super::*;

    fn noisy(w: usize, h: usize) -> Pixels {
        with_noise(w, h, 0.01)
    }

    /// A grey step with grainy, coloured noise.
    fn with_noise(w: usize, h: usize, much: f32) -> Pixels {
        let mut n = 7u32;
        let mut next = || { n = n.wrapping_mul(1_664_525).wrapping_add(1_013_904_223); (n >> 16) as f32 / 65535.0 - 0.5 };
        let px = (0..w * h).map(|i| {
            let base = if i % w < w / 2 { 0.3 } else { 0.7 };
            let grey = 3.5 * much * next();
            [0; 3].map(|_| base + grey + 3.5 * much * next())
        }).collect();
        Pixels { w, h, px }
    }

    /// Spread of brightness, and of red against green, within one side of the step.
    fn spread(p: &Pixels) -> (f32, f32) {
        let inside: Vec<[f32; 3]> = (20..p.h - 20).flat_map(|y| (20..p.w / 2 - 20).map(move |x| (x, y))).map(|(x, y)| p.px[y * p.w + x]).collect();
        let dev = |f: &dyn Fn(&[f32; 3]) -> f32| {
            let mean = inside.iter().map(f).sum::<f32>() / inside.len() as f32;
            (inside.iter().map(|p| (f(p) - mean).powi(2)).sum::<f32>() / inside.len() as f32).sqrt()
        };
        (dev(&|p| 0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2]), dev(&|p| p[0] - p[1]))
    }

    fn edge(p: &Pixels) -> f32 {
        let column = |x: usize| (0..p.h).map(|y| p.px[y * p.w + x][1]).sum::<f32>() / p.h as f32;
        column(p.w / 2 + 2) - column(p.w / 2 - 3)
    }

    #[test]
    fn each_slider_takes_out_its_own_noise_and_edges_stay() {
        let src = noisy(300, 200);
        let with = |noise, color_noise| reduce(&src, &Tuning { noise, color_noise, ..Default::default() }, 1.0, None);
        let (light, color) = spread(&src);
        let (light1, _) = spread(&with(0.5, 0.0));
        let (light2, color2) = spread(&with(0.0, 0.5));
        assert!(light1 < 0.6 * light, "{light} to {light1}");
        assert!(color2 < 0.5 * color && light2 > 0.7 * light, "{color} to {color2}, {light} to {light2}");
        for p in [with(0.5, 0.0), with(0.0, 0.5), with(1.0, 1.0)] {
            assert!(edge(&p) > 0.85 * edge(&src), "{} of {}", edge(&p), edge(&src));
            assert!(p.px.iter().flatten().all(|v| (0.0..=1.0).contains(v)));
        }
        assert_eq!(with(0.0, 0.0).px, src.px);
        assert!(reduce(&noisy(2, 1), &Tuning { noise: 1.0, color_noise: 1.0, ..Default::default() }, 0.3, None).px.len() == 2);
    }

    /// The colour noise of a JPEG comes in blotches. The slider used to do no more at 100 than at 25.
    #[test]
    fn color_noise_clears_blotches_and_more_so_at_higher_amounts() {
        let (w, h) = (320, 240);
        // Specks 5 pixels wide, with soft edges, in colour only. The right half is really another colour.
        let specks = with_noise(w / 5 + 2, h / 5 + 2, 0.02);
        let at = |x: usize, y: usize, c: usize| {
            let (fx, fy) = ((x % 5) as f32 / 5.0, (y % 5) as f32 / 5.0);
            let one = |dx: usize, dy: usize| { let p: [f32; 3] = specks.px[(y / 5 + dy) * specks.w + x / 5 + dx]; p[c] - (0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2]) };
            (one(0, 0) * (1.0 - fx) + one(1, 0) * fx) * (1.0 - fy) + (one(0, 1) * (1.0 - fx) + one(1, 1) * fx) * fy
        };
        let px = (0..w * h).map(|i| {
            let (x, y) = (i % w, i / w);
            let real = if x < w / 2 { [0.3, 0.3, 0.3] } else { [0.45, 0.25, 0.2] };
            [0, 1, 2].map(|c| real[c] + at(x, y, c))
        }).collect();
        let src = Pixels { w, h, px };
        let with = |color_noise| reduce(&src, &Tuning { color_noise, ..Default::default() }, 1.0, None);
        let (none, some, all) = (spread(&src).1, spread(&with(0.25)).1, spread(&with(1.0)).1);
        println!("blotches: {none} {some} {all}");
        assert!(some < 0.8 * none && all < 0.35 * none && all < 0.7 * some, "{none} {some} {all}");
        // The two real colours don't run into each other.
        let red = |p: &Pixels, x: usize| (0..h).map(|y| p.px[y * w + x][0] - p.px[y * w + x][2]).sum::<f32>() / h as f32;
        let p = with(1.0);
        let step = red(&p, w / 2 + 3) - red(&p, w / 2 - 4);
        assert!(step > 0.8 * 0.25, "{step}");
    }

    /// Doing a tall picture in strips leaves no seams, and a cut-out matches the same place in the whole.
    #[test]
    fn strips_and_cut_outs_match_the_whole() {
        let src = noisy(64, STRIP + 500);
        let tune = Tuning { noise: 0.6, color_noise: 0.6, ..Default::default() };
        let noise = measure(&src);
        let whole = reduce(&src, &tune, 1.0, Some(&noise));
        let from = STRIP - 300;
        let cut = Pixels { w: 64, h: 600, px: src.px[from * 64..(from + 600) * 64].to_vec() };
        let cut = reduce(&cut, &tune, 1.0, Some(&noise));
        for y in 200..400 {
            for x in 0..64 {
                let (a, b) = (whole.px[(from + y) * 64 + x], cut.px[y * 64 + x]);
                assert!((0..3).all(|c| (a[c] - b[c]).abs() < 0.004), "{x},{y}: {a:?} {b:?}");
            }
        }
    }

    /// Measuring by parts, as the actual-size view does, finds what measuring the whole does.
    #[test]
    fn measuring_by_parts_finds_the_same_noise() {
        for (w, h) in [(300, 200), (1800, 1600)] {
            let src = noisy(w, h);
            let parts = measure_parts([w, h], |[x, y], [pw, ph]| Pixels { w: pw, h: ph, px: (y..y + ph).flat_map(|row| src.px[row * w + x..row * w + x + pw].iter().copied()).collect() });
            assert_eq!(format!("{parts:?}"), format!("{:?}", measure(&src)));
        }
    }

    /// How much noise is left at each amount.
    #[test]
    #[ignore]
    fn strength() {
        for much in [0.005, 0.01, 0.02, 0.04] {
            let src = with_noise(400, 300, much);
            let start = spread(&src);
            for v in [0.1, 0.25, 0.5, 0.75, 1.0] {
                let l = spread(&reduce(&src, &Tuning { noise: v, ..Default::default() }, 1.0, None));
                let c = spread(&reduce(&src, &Tuning { color_noise: v, ..Default::default() }, 1.0, None));
                println!("noise {much} at {v}: light {:.2} color {:.2}", l.0 / start.0, c.1 / start.1);
            }
        }
    }

    /// Run with --ignored --release --nocapture to see how long photos take.
    #[test]
    #[ignore]
    fn speed() {
        let tune = Tuning { noise: 0.5, color_noise: 0.5, ..Default::default() };
        for (w, h) in [(700, 500), (2048, 1365), (6048, 4032)] {
            let src = noisy(w, h);
            let t = std::time::Instant::now();
            reduce(&src, &tune, 1.0, None);
            println!("{w}x{h}: {:?}", t.elapsed());
        }
    }

    /// What the sliders do to a real photo: PICCRAFT_NOISE_PHOTO is the photo, which is only read,
    /// and PICCRAFT_NOISE_OUT a folder for pictures of its middle.
    #[test]
    #[ignore]
    fn on_a_real_photo() {
        let (Ok(photo), Ok(out)) = (std::env::var("PICCRAFT_NOISE_PHOTO"), std::env::var("PICCRAFT_NOISE_OUT")) else { return };
        let full = image::open(photo).unwrap();
        for scale in [1.0f32, 0.5] {
            let img = if scale == 1.0 { full.clone() } else { full.resize(full.width() / 2, full.height() / 2, image::imageops::FilterType::Lanczos3) };
            let src = Pixels::from_image(&img.to_rgb8());
            let noise = measure(&src);
            println!("scale {scale}: {noise:?}");
            for v in [0.0, 0.25, 0.5, 1.0] {
                let t = std::time::Instant::now();
                let p = reduce(&src, &Tuning { color_noise: v, ..Default::default() }, scale, Some(&noise));
                let moved = p.px.iter().zip(&src.px).map(|(a, b)| (0..3).map(|c| (a[c] - b[c]).abs()).sum::<f32>()).sum::<f32>() / p.px.len() as f32 / 3.0 * 255.0;
                println!("  at {v}: changed by {moved:.2} levels, {:?}", t.elapsed());
                let bytes = p.to_rgb8().into_flattened();
                image::RgbImage::from_raw(p.w as u32, p.h as u32, bytes).unwrap().save(format!("{out}/s{scale}_{v}.png")).unwrap();
            }
        }
    }
}
