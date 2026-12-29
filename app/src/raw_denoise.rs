//! Denoise RAW: LightCraft's own noise removal, done on the sensor data before colors are made from it.
//!
//! It measures the photo's noise, then cleans each patch by comparing it with others like it. It is
//! LightCraft's built-in method, which needs no download. It takes several seconds, so the result is
//! kept while the photo is being edited, and the strength is chosen afterwards by mixing.

use craft_develop::raster::Rgb32f;
use craft_develop::sensor::RawDevelopExt;
use craft_raw::RawImage;
use image::RgbImage;
use lightcraft_denoise_core::{bayer::Layout, builtin, denoise_bayer, Control, Error, Gain, Params};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::SystemTime;

/// Samples this bright (white is 1) are clipped, and are left as the camera recorded them.
const CLIP: f32 = 0.99;
/// The parts of a photo done at the same time. The library takes no more.
const AT_ONCE: usize = 4;
pub const CANCELLED: &str = "Cancelled";
const NOT_BAYER: &str = "Denoise RAW can't be used on this file. It needs a RAW with the common Bayer sensor pattern, which leaves out Fujifilm X-Trans and RAWs already converted to color.";

/// How far it has come, and a way to stop it.
#[derive(Default)]
pub struct Progress {
    done: AtomicUsize,
    total: AtomicUsize,
    pub cancel: AtomicBool,
}

impl Progress {
    /// From 0 to 1.
    pub fn part(&self) -> f32 {
        self.done.load(Ordering::Relaxed) as f32 / self.total.load(Ordering::Relaxed).max(1) as f32
    }
}

/// The whole photo without its noise, upright as the camera held it.
pub struct CleanRaw {
    of: Source,
    pub image: RgbImage,
}

#[derive(Clone, PartialEq)]
struct Source(PathBuf, u64, Option<SystemTime>);

impl Source {
    fn of(path: &Path) -> Self {
        let meta = std::fs::metadata(path).ok();
        Self(path.to_path_buf(), meta.as_ref().map_or(0, |m| m.len()), meta.and_then(|m| m.modified().ok()))
    }
}

/// The last one made, for as long as something still uses it, so an export needn't do it again.
static LAST: Mutex<Weak<CleanRaw>> = Mutex::new(Weak::new());

pub fn clean(path: &Path, progress: &Progress) -> Result<Arc<CleanRaw>, String> {
    let of = Source::of(path);
    if let Some(last) = LAST.lock().unwrap_or_else(|e| e.into_inner()).upgrade().filter(|c| c.of == of) {
        return Ok(last);
    }
    let bytes = std::fs::read(path).map_err(|e| format!("Unable to open the RAW file: {e}"))?;
    let image = crate::disk_cache::develop_raw_clean(&bytes, progress)?;
    let made = Arc::new(CleanRaw { of, image });
    *LAST.lock().unwrap_or_else(|e| e.into_inner()) = Arc::downgrade(&made);
    Ok(made)
}

/// Part of the way (0 to 1) from the plain picture to the clean one.
pub fn mix(mut plain: RgbImage, clean: &RgbImage, amount: f32) -> RgbImage {
    if plain.dimensions() != clean.dimensions() { return plain; }
    for (p, c) in plain.iter_mut().zip(clean.iter()) {
        *p = (f32::from(*p) + (f32::from(*c) - f32::from(*p)) * amount + 0.5) as u8;
    }
    plain
}

/// The same as developing the RAW at full size, as the sensor's own red, green and blue, but clean.
pub fn develop(raw: &RawImage, progress: &Progress) -> Result<Rgb32f, String> {
    if raw.cpp != 1 || !raw.cfa.as_ref().is_some_and(craft_raw::Cfa::is_bayer) { return Err(NOT_BAYER.into()); }
    let sensor = raw.normalized().map_err(|e| format!("Unable to read the RAW's sensor data: {e}"))?;
    let layout = sensor.cfa.as_ref()
        .and_then(|c| Layout::from_cell([c.color_at(0, 0), c.color_at(1, 0), c.color_at(0, 1), c.color_at(1, 1)]))
        .ok_or(NOT_BAYER)?;
    let (w, h) = (sensor.width, sensor.height);
    let runner = builtin::Builtin { noise: builtin::measure_noise(&sensor.data, w, h), ..Default::default() };
    let params = Params { tile: builtin::TILE as usize, overlap: builtin::OVERLAP as usize, gain: Gain::None, clip: Some(CLIP), parallel: AT_ONCE };
    let report = |done, total| {
        progress.done.store(done, Ordering::Relaxed);
        progress.total.store(total, Ordering::Relaxed);
    };
    let control = Control { cancel: Some(&progress.cancel), progress: Some(&report) };
    // Threads of its own, so the rest of PicCraft keeps its share of the processor.
    let pool = rayon::ThreadPoolBuilder::new().num_threads(AT_ONCE).stack_size(16 << 20)
        .thread_name(|i| format!("raw-denoise-{i}")).build().map_err(|e| e.to_string())?;
    let made = pool.install(|| denoise_bayer(&sensor.data, w, h, layout, &runner, &params, &control)).map_err(|e| match e {
        Error::Cancelled => CANCELLED.to_string(),
        other => format!("The RAW could not be denoised: {other}"),
    })?;
    drop(sensor);
    Ok(raw.finish_demosaiced(Rgb32f { width: made.width, height: made.height, data: made.data }))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A gray ramp with a dark bar, as a Bayer sensor sees it, with a photo's kind of noise.
    pub(crate) fn noisy_sensor(w: usize, h: usize) -> Vec<u16> {
        let mut seed = 0x2545_F491_4F6C_DD1Du64;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed >> 40) as f32 / (1u64 << 24) as f32
        };
        (0..w * h).map(|i| {
            let (x, y) = (i % w, i / w);
            let light = if y > h / 2 && y < h / 2 + 12 { 0.03 } else { 0.05 + 0.25 * x as f32 / w as f32 };
            let bell: f32 = (0..12).map(|_| next()).sum::<f32>() - 6.0;
            ((light + bell * (0.002 * light + 0.0001).sqrt()).clamp(0.0, 1.0) * 65535.0) as u16
        }).collect()
    }

    /// How much neighbours differ, in a part that is nearly flat.
    pub(crate) fn roughness(img: &RgbImage) -> f32 {
        let (w, h) = img.dimensions();
        let (mut sum, mut n) = (0.0, 0.0);
        for y in h / 8..h / 4 { for x in w / 4..w * 3 / 4 {
            let (a, b) = (img.get_pixel(x, y).0, img.get_pixel(x + 2, y).0);
            for c in 0..3 { sum += (f32::from(a[c]) - f32::from(b[c])).powi(2); n += 1.0; }
        } }
        f32::sqrt(sum / n)
    }

    #[test]
    fn noise_goes_and_edges_stay() {
        let bytes = crate::export::tests::dng_of(400, 300, &noisy_sensor(400, 300), 1);
        let clean = crate::disk_cache::develop_raw_clean(&bytes, &Progress::default()).unwrap();
        let dir = std::env::temp_dir().join(format!("piccraft_clean_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.dng");
        std::fs::write(&file, &bytes).unwrap();
        let plain = crate::disk_cache::decode_source_for_export(&file, 0, &Default::default()).unwrap().image.into_rgb8();
        assert_eq!(plain.dimensions(), clean.dimensions(), "the two can be mixed");
        assert!(roughness(&clean) < roughness(&plain) / 3.0, "{} {}", roughness(&clean), roughness(&plain));
        assert!(mix(plain.clone(), &clean, 0.0) == plain && mix(plain.clone(), &clean, 1.0) == clean);
        // As bright as before, and the dark bar is as dark.
        let mean = |img: &RgbImage, rows: std::ops::Range<u32>| {
            let n = rows.len() as f32 * 100.0;
            rows.flat_map(|y| (250..350).map(move |x| (x, y))).map(|(x, y)| f32::from(img.get_pixel(x, y).0[1])).sum::<f32>() / n
        };
        for rows in [40..80, 153..160] {
            let (a, b) = (mean(&plain, rows.clone()), mean(&clean, rows));
            assert!((a - b).abs() < 6.0, "{a} {b}");
        }
        assert!(mean(&clean, 40..80) > mean(&clean, 153..160) + 50.0);

        // Kept only while in use, and stopped when asked.
        let made = super::clean(&file, &Progress::default()).unwrap();
        assert_eq!(made.image, clean);
        let stopped = Progress::default();
        stopped.cancel.store(true, Ordering::Relaxed);
        std::fs::write(dir.join("b.dng"), &bytes).unwrap();
        assert_eq!(super::clean(&dir.join("b.dng"), &stopped).err().as_deref(), Some(CANCELLED));
        assert_eq!(std::fs::read(&file).unwrap(), bytes);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_sensor_with_another_pattern_is_refused() {
        let bytes = crate::export::tests::dng_of(96, 64, &vec![20_000; 96 * 64], 1);
        let mut raw = craft_raw::decode(&bytes).unwrap();
        raw.cfa = None;
        assert_eq!(develop(&raw, &Progress::default()).err().as_deref(), Some(NOT_BAYER));
    }

    /// `PICCRAFT_DENOISE_SIZE=6000x4000 cargo test --release how_long -- --ignored --nocapture`
    #[test]
    #[ignore = "a measurement"]
    fn how_long_a_raw_takes() {
        let size = std::env::var("PICCRAFT_DENOISE_SIZE").unwrap_or("3000x2000".into());
        let (w, h) = size.split_once('x').map(|(w, h)| (w.parse().unwrap(), h.parse().unwrap())).unwrap();
        let bytes = crate::export::tests::dng_of(w, h, &noisy_sensor(w as usize, h as usize), 1);
        let began = std::time::Instant::now();
        let plain = crate::disk_cache::develop_raw_clean(&bytes, &Progress::default()).unwrap();
        println!("{size}: {:.1} s, roughness {}", began.elapsed().as_secs_f32(), roughness(&plain));
    }
}
