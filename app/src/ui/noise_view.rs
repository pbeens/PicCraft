//! A small window that shows part of a photo at its actual size, to judge noise by. The picture
//! being edited is a smaller copy, in which most noise is averaged away.

use crate::disk_cache::{DiskCache, PhotoDescriptor};
use crate::model::PhotoItem;
use crate::noise_reduction as noise;
use crate::raw_denoise::CleanRaw;
use crate::photo_edit::{render, Edits, Pixels, Tuning, Values};
use crate::color_profile::ToSrgb;
use egui::ColorImage;
use image::RgbImage;
use std::sync::{mpsc, Arc};

/// More of the photo than is shown, so its edges come out as they will in the whole photo.
const AROUND: usize = 96;

/// What to show.
#[derive(Clone)]
pub struct Wanted {
    pub photo: PhotoItem,
    pub rotation: u8,
    /// As in `Edits::camera_start`.
    pub camera: Option<bool>,
    pub tune: Tuning,
    pub sharpen: Option<Values>,
    /// The RAW without its noise, and how much of it to use.
    pub clean: Option<(Arc<CleanRaw>, f32)>,
    /// The middle, from 0 to 1 across and down the photo.
    pub at: [f32; 2],
    /// Size in pixels.
    pub size: [usize; 2],
}

impl PartialEq for Wanted {
    fn eq(&self, o: &Self) -> bool {
        self.photo.key == o.photo.key && self.rotation == o.rotation && self.camera == o.camera && self.tune == o.tune && self.sharpen == o.sharpen && self.at == o.at && self.size == o.size
            && match (&self.clean, &o.clean) { (None, None) => true, (Some((a, x)), Some((b, y))) => Arc::ptr_eq(a, b) && x == y, _ => false }
    }
}

pub struct Seen {
    pub wanted: Wanted,
    /// The part of the photo, and the whole photo's size.
    pub result: Result<(ColorImage, [usize; 2]), String>,
}

/// Works on its own thread, which ends when this is dropped. Only the newest request is drawn.
pub struct NoiseView {
    ask: mpsc::Sender<Wanted>,
    seen: mpsc::Receiver<Seen>,
    asked: Option<Wanted>,
}

struct Open {
    photo: (String, u8, Option<bool>),
    image: RgbImage,
    /// From the photo's own colors to the screen's.
    to_srgb: Option<Arc<ToSrgb>>,
    /// The RAW without its noise, and the quarter turns that make it match `image`. The editor holds
    /// it as well, so there is no second copy.
    clean: Option<(Arc<CleanRaw>, u8)>,
    /// How noisy the colors are, and the amount of `clean` that was measured with.
    colors: Option<(f32, craft_develop::nrc_joint::JointNoise)>,
}

impl NoiseView {
    pub fn new(disk: Arc<DiskCache>, ctx: egui::Context) -> Self {
        let (ask, jobs) = mpsc::channel::<Wanted>();
        let (tx, seen) = mpsc::channel();
        std::thread::spawn(move || {
            let mut open: Option<Open> = None;
            while let Ok(mut wanted) = jobs.recv() {
                while let Ok(newer) = jobs.try_recv() { wanted = newer; }
                let photo = (wanted.photo.key.clone(), wanted.rotation, wanted.camera);
                let mut failed = None;
                if open.as_ref().is_none_or(|o| o.photo != photo) {
                    open = None;
                    match read(&disk, &wanted) {
                        Ok((image, to_srgb)) => open = Some(Open { photo, image, to_srgb, clean: None, colors: None }),
                        Err(reason) => failed = Some(reason),
                    }
                }
                if let (Some(open), Some((clean, _))) = (&mut open, &wanted.clean) {
                    if open.clean.as_ref().is_none_or(|(c, _)| !Arc::ptr_eq(c, clean)) {
                        let turn = disk.clean_turn(&PhotoDescriptor::from_item(&wanted.photo), wanted.rotation);
                        open.clean = (turned_size(&clean.image, turn) == turned_size(&open.image, 0)).then(|| (clean.clone(), turn));
                        open.colors = None;
                    }
                }
                let result = match &mut open {
                    Some(open) => Ok((draw(open, &wanted), turned_size(&open.image, 0))),
                    None => Err(failed.unwrap_or_default()),
                };
                if tx.send(Seen { wanted, result }).is_err() { return; }
                ctx.request_repaint();
            }
        });
        Self { ask, seen, asked: None }
    }

    pub fn want(&mut self, wanted: Wanted) {
        if self.asked.as_ref() != Some(&wanted) {
            self.asked = Some(wanted.clone());
            let _ = self.ask.send(wanted);
        }
    }

    pub fn newest(&self) -> Option<Seen> {
        self.seen.try_iter().last()
    }
}

fn read(disk: &DiskCache, wanted: &Wanted) -> Result<(RgbImage, Option<Arc<ToSrgb>>), String> {
    let (image, colors) = disk.full_picture(&PhotoDescriptor::from_item(&wanted.photo), wanted.rotation, wanted.camera).map_err(|e| e.message().to_string())?;
    if image.width() == 0 || image.height() == 0 { return Err("The picture is empty".into()); }
    Ok((image, colors))
}

/// Its size after this many quarter turns.
fn turned_size(image: &RgbImage, turn: u8) -> [usize; 2] {
    let (w, h) = (image.width() as usize, image.height() as usize);
    if turn % 2 == 1 { [h, w] } else { [w, h] }
}

/// Part of the picture as it is after this many quarter turns clockwise.
fn cut(image: &RgbImage, turn: u8, [x, y]: [usize; 2], [w, h]: [usize; 2]) -> Pixels {
    let (iw, ih) = (image.width() as usize, image.height() as usize);
    let bytes = image.as_raw();
    let px = (y..y + h).flat_map(|y| (x..x + w).map(move |x| match turn % 4 {
        1 => (y, ih - 1 - x),
        2 => (iw - 1 - x, ih - 1 - y),
        3 => (iw - 1 - y, x),
        _ => (x, y),
    })).map(|(x, y)| {
        let at = (y * iw + x) * 3;
        [0, 1, 2].map(|c| f32::from(bytes[at + c]) / 255.0)
    }).collect();
    Pixels { w, h, px }
}

/// Where a part of this size starts, kept inside the photo.
fn corner(whole: [usize; 2], at: [f32; 2], size: [usize; 2]) -> [usize; 2] {
    [0, 1].map(|i| ((at[i] * whole[i] as f32) as usize).saturating_sub(size[i] / 2).min(whole[i] - size[i]))
}

/// Part of the photo, with as much of the clean RAW as is wanted.
fn mixed(open: &Open, amount: f32, at: [usize; 2], size: [usize; 2]) -> Pixels {
    let plain = cut(&open.image, 0, at, size);
    match &open.clean {
        Some((clean, turn)) if amount > 0.0 => plain.toward(&cut(&clean.image, *turn, at, size), amount),
        _ => plain,
    }
}

fn draw(open: &mut Open, wanted: &Wanted) -> ColorImage {
    let amount = wanted.clean.as_ref().map_or(0.0, |(_, amount)| *amount);
    let whole = turned_size(&open.image, 0);
    if noise::in_use(&wanted.tune) && open.colors.as_ref().is_none_or(|(a, _)| *a != amount) {
        open.colors = Some((amount, noise::measure_parts(whole, |at, size| mixed(open, amount, at, size))));
    }
    let size = [0, 1].map(|i| wanted.size[i].clamp(1, whole[i]));
    let start = corner(whole, wanted.at, size);
    let from = start.map(|v| v.saturating_sub(AROUND));
    let to = [0, 1].map(|i| (start[i] + size[i] + AROUND).min(whole[i]));
    let part = mixed(open, amount, from, [to[0] - from[0], to[1] - from[1]]);
    let part = noise::reduce(&part, &wanted.tune, 1.0, open.colors.as_ref().map(|(_, c)| c));
    // Light and Color change how much the noise shows. Clarity and Dehaze need the whole photo.
    let tune = Tuning { texture: 0.0, clarity: 0.0, dehaze: 0.0, noise: 0.0, color_noise: 0.0, ..wanted.tune };
    let mut part = render(&part, &Edits { tune, ..Default::default() }).pixels;
    // Measured by the whole photo, so it looks as it will there.
    crate::photo_edit::texture(&mut part, wanted.tune.texture, whole[0].min(whole[1]) as f32);
    if let Some(values) = &wanted.sharpen { crate::photo_edit::sharpen(&mut part, values, whole[0].min(whole[1]) as f32); }
    let rgb = part.to_rgb8();
    let (left, top) = (start[0] - from[0], start[1] - from[1]);
    let pixels = (top..top + size[1]).flat_map(|y| &rgb[y * part.w + left..y * part.w + left + size[0]])
        .copied().collect();
    crate::color_profile::on_screen(size, pixels, open.to_srgb.as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_part_stays_inside_the_photo() {
        assert_eq!(corner([1000, 800], [0.5, 0.5], [200, 100]), [400, 350]);
        assert_eq!(corner([1000, 800], [0.0, 1.0], [200, 100]), [0, 700]);
        assert_eq!(corner([50, 40], [0.9, 0.9], [50, 40]), [0, 0]);
    }

    #[test]
    fn a_part_of_a_turned_photo_is_what_turning_all_of_it_gives() {
        let photo = RgbImage::from_fn(7, 5, |x, y| image::Rgb([x as u8 * 30, y as u8 * 50, 9]));
        for turn in 0..4 {
            let all = crate::disk_cache::apply_rotation(image::DynamicImage::ImageRgb8(photo.clone()), turn).into_rgb8();
            assert_eq!(turned_size(&photo, turn), [all.width() as usize, all.height() as usize]);
            assert_eq!(cut(&photo, turn, [1, 2], [3, 2]).px, cut(&all, 0, [1, 2], [3, 2]).px, "{turn}");
        }
    }

    /// The memory in use, in MB, as Activity Monitor counts it.
    #[cfg(target_os = "macos")]
    fn memory() -> f64 {
        extern "C" { fn proc_pid_rusage(pid: i32, flavor: i32, buffer: *mut u64) -> i32; }
        let mut found = [0u64; 64];
        assert_eq!(unsafe { proc_pid_rusage(std::process::id() as i32, 0, found.as_mut_ptr()) }, 0);
        found[9] as f64 / 1e6
    }

    /// What editing a RAW takes: PICCRAFT_MEMORY_PHOTO is the photo, which is only read.
    /// Run with --ignored --nocapture.
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "a measurement"]
    fn how_much_memory() {
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::time::{Duration, Instant};
        let Ok(path) = std::env::var("PICCRAFT_MEMORY_PHOTO") else { return };
        let path = std::path::PathBuf::from(path);
        fn step<T>(name: &str, work: impl FnOnce() -> T) -> T {
            let (before, stop) = (memory(), AtomicBool::new(false));
            let began = Instant::now();
            let (out, most) = std::thread::scope(|s| {
                let most = s.spawn(|| {
                    let mut most = 0f64;
                    while !stop.load(Ordering::Relaxed) { most = most.max(memory()); std::thread::sleep(Duration::from_millis(2)); }
                    most
                });
                let out = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work));
                stop.store(true, Ordering::Relaxed);
                (out, most.join().unwrap())
            });
            let out = out.unwrap_or_else(|e| std::panic::resume_unwind(e));
            let took = began.elapsed().as_secs_f32();
            std::thread::sleep(Duration::from_millis(300));
            println!("{name:<26} before {before:>5.0}  most {most:>5.0}  after {:>5.0} MB  {took:.2} s", memory());
            out
        }
        // The same number for the same picture, to compare two versions of PicCraft.
        fn mark(what: &impl std::hash::Hash) -> u64 {
            use std::hash::{DefaultHasher, Hasher};
            let mut h = DefaultHasher::new();
            what.hash(&mut h);
            h.finish()
        }
        let disk = Arc::new(DiskCache::new(crate::disk_cache::CacheConfig::in_memory_only(2048)));
        let photo = PhotoItem {
            key: path.to_string_lossy().into_owned(), source: crate::model::PhotoSource::Disk(path.clone()), filename: String::new(),
            folder_key: String::new(), folder_name: String::new(), file_size: 1, modified_secs: 1, format_label: String::new(), dimensions: None,
        };
        // The whole test gives up rather than hang.
        std::thread::spawn(|| { std::thread::sleep(Duration::from_secs(100)); eprintln!("gave up"); std::process::exit(1) });
        let mut view = NoiseView::new(disk.clone(), egui::Context::default());
        let mut wanted = Wanted { photo: photo.clone(), rotation: 0, camera: Some(false), tune: Tuning::default(), sharpen: None, clean: None, at: [0.5, 0.5], size: [600, 320] };
        let mut seen = Vec::new();
        let mut show = |name: &str, wanted: &Wanted| step(name, || {
            view.want(wanted.clone());
            loop {
                if let Some(seen) = view.newest() { break mark(&seen.result.unwrap().0.pixels); }
                std::thread::sleep(Duration::from_millis(5));
            }
        });
        seen.push(show("full-size view", &wanted));
        wanted.tune.color_noise = 0.25;
        seen.push(show("color noise", &wanted));
        let clean = step("Denoise RAW", || crate::raw_denoise::clean(&path, &Default::default()).unwrap());
        wanted.clean = Some((clean.clone(), 0.6));
        seen.push(show("view of the denoised RAW", &wanted));
        wanted.at = [0.4, 0.4];
        seen.push(show("another part of it", &wanted));
        let small = step("preview-size clean copy", || disk.clean_copy(&PhotoDescriptor::from_item(&photo), 0, &clean.image, [2048, 1536]));
        let edits = Edits { tune: wanted.tune, raw_denoise: 0.6, camera_start: Some(false), ..Default::default() };
        let small = Pixels::from_rgba(2048, 1536, small.pixels.iter().map(|p| p.to_array()));
        let moved = Edits { tune: Tuning { exposure: 0.3, clarity: 0.2, ..Default::default() }, ..Default::default() };
        step("a slider moved 30 times", || for _ in 0..30 { render(&small, &moved); });
        let saved = step("full-size save", || crate::export::edited_files(&path, 0, &edits, &Default::default(), false, &[0]).unwrap());
        println!("pictures: {seen:x?} {:x} {:x}", mark(&small.to_rgb8()), mark(&saved));
        drop((view, wanted, clean, small, saved));
        std::thread::sleep(Duration::from_millis(500));
        println!("closed: {:.0} MB", memory());
    }
}
