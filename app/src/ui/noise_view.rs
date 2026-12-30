//! A small window that shows part of a photo at its actual size, to judge noise by. The picture
//! being edited is a smaller copy, in which most noise is averaged away.

use crate::disk_cache::{DiskCache, PhotoDescriptor};
use crate::model::PhotoItem;
use crate::noise_reduction as noise;
use crate::raw_denoise::CleanRaw;
use crate::photo_edit::{render, Edits, Pixels, Tuning};
use crate::color_profile::ToSrgb;
use egui::ColorImage;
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
    /// The RAW without its noise, and how much of it to use.
    pub clean: Option<(Arc<CleanRaw>, f32)>,
    /// The middle, from 0 to 1 across and down the photo.
    pub at: [f32; 2],
    /// Size in pixels.
    pub size: [usize; 2],
}

impl PartialEq for Wanted {
    fn eq(&self, o: &Self) -> bool {
        self.photo.key == o.photo.key && self.rotation == o.rotation && self.camera == o.camera && self.tune == o.tune && self.at == o.at && self.size == o.size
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
    image: ColorImage,
    /// From the photo's own colors to the screen's.
    to_srgb: Option<Arc<ToSrgb>>,
    /// The RAW without its noise, as large as `image`.
    clean: Option<(Arc<CleanRaw>, ColorImage)>,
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
                        let image = disk.clean_copy(&PhotoDescriptor::from_item(&wanted.photo), wanted.rotation, &clean.image, None);
                        open.clean = (image.size == open.image.size).then(|| (clean.clone(), image));
                        open.colors = None;
                    }
                }
                let result = match &mut open {
                    Some(open) => Ok((draw(open, &wanted), open.image.size)),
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

fn read(disk: &DiskCache, wanted: &Wanted) -> Result<(ColorImage, Option<Arc<ToSrgb>>), String> {
    let (image, colors) = disk.full_picture(&PhotoDescriptor::from_item(&wanted.photo), wanted.rotation, wanted.camera).map_err(|e| e.message().to_string())?;
    if image.size.contains(&0) { return Err("The picture is empty".into()); }
    Ok((image, colors))
}

fn cut(image: &ColorImage, [x, y]: [usize; 2], [w, h]: [usize; 2]) -> Pixels {
    let rows = (y..y + h).flat_map(|row| &image.pixels[row * image.size[0] + x..row * image.size[0] + x + w]);
    Pixels::from_rgba(w, h, rows.map(|p| p.to_array()))
}

/// Where a part of this size starts, kept inside the photo.
fn corner(whole: [usize; 2], at: [f32; 2], size: [usize; 2]) -> [usize; 2] {
    [0, 1].map(|i| ((at[i] * whole[i] as f32) as usize).saturating_sub(size[i] / 2).min(whole[i] - size[i]))
}

/// Part of the photo, with as much of the clean RAW as is wanted.
fn mixed(open: &Open, amount: f32, at: [usize; 2], size: [usize; 2]) -> Pixels {
    let plain = cut(&open.image, at, size);
    match &open.clean {
        Some((_, clean)) if amount > 0.0 => plain.toward(&cut(clean, at, size), amount),
        _ => plain,
    }
}

fn draw(open: &mut Open, wanted: &Wanted) -> ColorImage {
    let amount = wanted.clean.as_ref().map_or(0.0, |(_, amount)| *amount);
    if noise::in_use(&wanted.tune) && open.colors.as_ref().is_none_or(|(a, _)| *a != amount) {
        open.colors = Some((amount, noise::measure(&mixed(open, amount, [0, 0], open.image.size))));
    }
    let whole = open.image.size;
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
}
