//! Finds Nikon High Efficiency NEFs, whose sensor data PicCraft can't read, and asks for Adobe's
//! DNG Converter, which PicCraft runs to convert them.

use crate::theme::palette;
use egui::{Align2, Color32, Key, RichText, Vec2};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc;

pub const TITLE: &str = "Nikon High Efficiency RAW Files";
pub const DOWNLOAD: &str = "Get Adobe DNG Converter";
pub const LATER: &str = "Remind Me Later";
pub const CONVERTER_PAGE: &str = "https://helpx.adobe.com/camera-raw/using/adobe-dng-converter.html";

/// How many of a folder's NEFs are looked at. Each is read whole, and a camera seldom changes its setting.
const SAMPLES: usize = 3;

/// What is on screen: the library's generation, how many photos are listed, the first of them, and
/// the open photo.
pub type View = (u64, usize, Option<usize>, Option<String>);

/// Looks in the background for the first High Efficiency NEF, until one was found.
#[derive(Default)]
pub struct NefCheck {
    view: Option<View>,
    looked_at: HashSet<PathBuf>,
    rx: Option<mpsc::Receiver<Option<PathBuf>>>,
    found: Option<PathBuf>,
    told: bool,
}

impl NefCheck {
    /// `listed` gives the photos on screen, and is only asked when `view` is a new one.
    pub fn update(&mut self, view: View, listed: impl FnOnce() -> Vec<PathBuf>, ctx: &egui::Context) {
        if self.told || self.found.is_some() { return; }
        if let Some(rx) = &self.rx {
            match rx.try_recv() {
                Err(mpsc::TryRecvError::Empty) => return,
                answer => self.found = answer.ok().flatten(),
            }
            self.rx = None;
            if self.found.is_some() { return; }
        }
        if self.view.as_ref() == Some(&view) { return; }
        self.view = Some(view);
        let mut files = samples(listed());
        files.retain(|f| self.looked_at.insert(f.clone()));
        if files.is_empty() { return; }
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(files.into_iter().find(|f| crate::disk_cache::sensor_data(f) == crate::disk_cache::SensorData::HighEfficiency));
            ctx.request_repaint();
        });
    }

    pub fn waiting_to_tell(&self) -> bool {
        self.found.is_some() && !self.told
    }

    /// The file that was found, once: the window opens by itself a single time.
    pub fn tell(&mut self) -> Option<PathBuf> {
        self.told = true;
        self.found.take()
    }
}

/// The first, the middle and the last NEF.
fn samples(mut files: Vec<PathBuf>) -> Vec<PathBuf> {
    files.retain(|f| is_nef(f));
    if files.len() <= SAMPLES { return files; }
    let last = files.len() - 1;
    (0..SAMPLES).map(|i| files[i * last / (SAMPLES - 1)].clone()).collect()
}

fn is_nef(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case("nef"))
}

fn asked_id() -> egui::Id { egui::Id::new("nef_help_asked") }

/// The Edit panel's button was clicked.
pub fn ask(ctx: &egui::Context) {
    ctx.data_mut(|d| d.insert_temp(asked_id(), true));
}

pub fn take_asked(ctx: &egui::Context) -> bool {
    ctx.data_mut(|d| d.remove_temp::<bool>(asked_id())).is_some()
}

pub struct NefHelp {
    /// The file this is about.
    pub name: String,
    /// It opened by itself, and will again the next time PicCraft runs.
    pub by_itself: bool,
}

impl NefHelp {
    /// Returns whether it stays open.
    pub fn show(&self, ctx: &egui::Context) -> bool {
        let mut open = true;
        crate::ui::collage::dim_behind(ctx, "nef_help_behind");
        egui::Window::new("nef_help")
            .title_bar(false)
            .frame(crate::theme::window_frame(&ctx.style()))
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                ui.set_width(460.0);
                if crate::theme::window_title_bar(ui, TITLE) { open = false; }
                crate::theme::window_body(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 8.0;
                    ui.label(RichText::new(if cfg!(target_os = "linux") { "These files have to be converted to DNG with Adobe's free DNG Converter, which runs on Windows and Mac." }
                        else { "Install Adobe's free DNG Converter, and PicCraft will convert these files to DNG for you." }).strong());
                    ui.label(format!("PicCraft needs it to read the RAW data in Nikon's High Efficiency files, such as {}. Until then, you see and edit the JPEG your camera stored inside them.", self.name));
                    ui.horizontal(|ui| {
                        let button = |text: RichText| egui::Button::new(text).min_size(Vec2::new(92.0, 28.0));
                        // The window stays, as it says what happens next.
                        if ui.add(button(RichText::new(DOWNLOAD).color(Color32::WHITE)).fill(palette::ALIST_SELECTED)).on_hover_text(CONVERTER_PAGE).clicked() {
                            ctx.open_url(egui::OpenUrl::new_tab(CONVERTER_PAGE));
                        }
                        if ui.add(button(RichText::new(if self.by_itself { LATER } else { "Close" }))).clicked() { open = false; }
                    });
                });
            });
        open && !ctx.input(|i| i.key_pressed(Key::Escape))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_few_nefs_stand_for_a_folder() {
        let names = |n: usize| (0..n).map(|i| PathBuf::from(format!("{i}.NEF"))).collect::<Vec<_>>();
        assert_eq!(samples(names(2)), names(2));
        assert_eq!(samples(names(101)), ["0.NEF", "50.NEF", "100.NEF"].map(PathBuf::from));
        assert!(samples(vec!["a.jpg".into(), "b.dng".into(), "c.nrw".into()]).is_empty());
    }
}
