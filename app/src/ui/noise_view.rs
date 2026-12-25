//! A small window that shows part of a photo at its actual size, to judge noise by. The picture
//! being edited is a smaller copy, in which most noise is averaged away.

use crate::disk_cache::{DiskCache, PhotoDescriptor};
use crate::model::PhotoItem;
use crate::noise_reduction as noise;
use crate::photo_edit::{render, Edits, Pixels, Tuning};
use egui::{Color32, ColorImage};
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
    /// The middle, from 0 to 1 across and down the photo.
    pub at: [f32; 2],
    /// Size in pixels.
    pub size: [usize; 2],
}

impl PartialEq for Wanted {
    fn eq(&self, o: &Self) -> bool {
        self.photo.key == o.photo.key && self.rotation == o.rotation && self.camera == o.camera && self.tune == o.tune && self.at == o.at && self.size == o.size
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
    colors: craft_develop::nrc_joint::JointNoise,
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
                        Ok(image) => {
                            let whole = cut(&image, [0, 0], image.size);
                            open = Some(Open { photo, colors: noise::measure(&whole), image });
                        }
                        Err(reason) => failed = Some(reason),
                    }
                }
                let result = match &open {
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

fn read(disk: &DiskCache, wanted: &Wanted) -> Result<ColorImage, String> {
    let image = disk.full_picture(&PhotoDescriptor::from_item(&wanted.photo), wanted.rotation, wanted.camera).map_err(|e| e.message().to_string())?;
    if image.size.contains(&0) { return Err("The picture is empty".into()); }
    Ok(image)
}

fn cut(image: &ColorImage, [x, y]: [usize; 2], [w, h]: [usize; 2]) -> Pixels {
    let rows = (y..y + h).flat_map(|row| &image.pixels[row * image.size[0] + x..row * image.size[0] + x + w]);
    Pixels::from_rgba(w, h, rows.map(|p| p.to_array()))
}

/// Where a part of this size starts, kept inside the photo.
fn corner(whole: [usize; 2], at: [f32; 2], size: [usize; 2]) -> [usize; 2] {
    [0, 1].map(|i| ((at[i] * whole[i] as f32) as usize).saturating_sub(size[i] / 2).min(whole[i] - size[i]))
}

fn draw(open: &Open, wanted: &Wanted) -> ColorImage {
    let whole = open.image.size;
    let size = [0, 1].map(|i| wanted.size[i].clamp(1, whole[i]));
    let start = corner(whole, wanted.at, size);
    let from = start.map(|v| v.saturating_sub(AROUND));
    let to = [0, 1].map(|i| (start[i] + size[i] + AROUND).min(whole[i]));
    let part = cut(&open.image, from, [to[0] - from[0], to[1] - from[1]]);
    let part = noise::reduce(&part, &wanted.tune, 1.0, Some(&open.colors));
    // Light and Color change how much the noise shows. The rest needs the whole photo.
    let tune = Tuning { texture: 0.0, clarity: 0.0, dehaze: 0.0, noise: 0.0, color_noise: 0.0, ..wanted.tune };
    let part = render(&part, &Edits { tune, ..Default::default() }).pixels;
    let rgb = part.to_rgb8();
    let (left, top) = (start[0] - from[0], start[1] - from[1]);
    let pixels = (top..top + size[1]).flat_map(|y| &rgb[y * part.w + left..y * part.w + left + size[0]])
        .map(|p| Color32::from_rgb(p[0], p[1], p[2])).collect();
    ColorImage { size, pixels }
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
