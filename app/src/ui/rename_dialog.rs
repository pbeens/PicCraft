//! The window for renaming one photo, or several photos with a shared name and a number.

use crate::file_ops::{plan_photo_renames, rename_raws_too, FolderNames, PlannedPhotoMove};
use crate::theme::palette;
use egui::{Color32, Rounding, Vec2};
use std::collections::HashMap;
use std::path::PathBuf;

pub struct RenameDialog {
    /// Library key and path of each photo, in the order they are numbered.
    photos: Vec<(String, PathBuf)>,
    /// The RAW that goes with a photo, by the photo's key. It gets the same new name.
    raws: HashMap<String, (String, PathBuf)>,
    name: String,
    /// What the name box held when the window opened.
    first_name: String,
    names_in_use: FolderNames,
    /// Some of these photos have faces or a rotation saved by Picasa under their current names.
    has_picasa_data: bool,
    error: Option<String>,
    just_opened: bool,
}

pub enum RenameChoice {
    KeepOpen,
    Cancel,
    Rename(Vec<PlannedPhotoMove>),
}

impl RenameDialog {
    /// Returns `None` when there is nothing to rename.
    pub fn new(
        photos: Vec<(String, PathBuf)>,
        raws: HashMap<String, (String, PathBuf)>,
    ) -> Option<Self> {
        let name = photos.first()?.1.file_stem()?.to_string_lossy().to_string();
        let mut picasa = std::collections::HashMap::new();
        let has_picasa_data = photos.iter().any(|(_, path)| {
            let (Some(folder), Some(file)) = (path.parent(), path.file_name()) else {
                return false;
            };
            let saved = picasa
                .entry(folder.to_path_buf())
                .or_insert_with(|| crate::embedded_keywords::load_picasa_ini_folder(folder));
            let file = file.to_string_lossy().to_ascii_lowercase();
            saved.rotations.contains_key(&file) || saved.people_by_file.contains_key(&file)
        });
        Some(Self {
            names_in_use: FolderNames::read(photos.iter().map(|(_, p)| p.as_path())),
            photos,
            raws,
            first_name: name.clone(),
            name,
            has_picasa_data,
            error: None,
            just_opened: true,
        })
    }

    /// Keeps the window open after the rename failed, with the reason.
    pub fn show_error(&mut self, error: String) {
        self.names_in_use = FolderNames::read(self.photos.iter().map(|(_, p)| p.as_path()));
        self.error = Some(error);
    }

    pub fn show(&mut self, ctx: &egui::Context) -> RenameChoice {
        let count = self.photos.len();
        let title = match count {
            1 => "Rename Photo".to_string(),
            n => format!("Rename {n} Photos"),
        };
        let mut open = true;
        let mut submit = false;
        let mut cancel = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let mut plan = Err(String::new());
        egui::Window::new("rename_photos")
            .title_bar(false)
            .frame(crate::theme::window_frame(&ctx.style()))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                if crate::theme::window_title_bar(ui, &title) {
                    open = false;
                }
                crate::theme::window_body(ui, |ui| {
                    ui.set_width(420.0);
                    let note = |text: String| {
                        egui::RichText::new(text).size(11.5).color(palette::TEXT_MUTED)
                    };
                    let problem = |text: &str| {
                        egui::RichText::new(text).size(11.5).color(Color32::from_rgb(0xA6, 0x3A, 0x33))
                    };
                    let extension = self.photos[0]
                        .1
                        .extension()
                        .filter(|_| count == 1)
                        .map(|e| format!(".{}", e.to_string_lossy()));
                    ui.label(if count == 1 { "New name:" } else { "Name for all of them:" });
                    ui.add_space(2.0);
                    // A set height: otherwise each row fills the screen from top to bottom.
                    let row = Vec2::new(ui.available_width(), 24.0);
                    let right_to_left = egui::Layout::right_to_left(egui::Align::Center);
                    ui.allocate_ui_with_layout(row, right_to_left, |ui| {
                        if let Some(ext) = extension {
                            ui.label(ext);
                        }
                        self.show_name_box(ui, &mut submit);
                    });

                    // After the text box, so it uses what was just typed.
                    plan = plan_photo_renames(&self.photos, &self.name, &self.names_in_use)
                        .and_then(|mut items| {
                            rename_raws_too(&mut items, &self.raws, &self.names_in_use)?;
                            Ok(items)
                        });
                    ui.add_space(6.0);
                    match &plan {
                        Ok(items) if count > 1 => {
                            ui.label(note(format!(
                                "{}  to  {}, numbered in the order shown.",
                                items[0].dest_filename,
                                items[count - 1].dest_filename
                            )));
                        }
                        Ok(_) => {}
                        // Nothing typed yet, so nothing is wrong yet.
                        Err(_) if self.name == self.first_name => {}
                        Err(reason) => {
                            ui.label(problem(reason));
                        }
                    }
                    if !self.raws.is_empty() {
                        ui.add_space(4.0);
                        ui.label(note(match (count, self.raws.len()) {
                            (1, _) => "This is a RAW/JPEG pair. Both files get the new name.".to_string(),
                            (_, 1) => "One of these is a RAW/JPEG pair. Both its files get the same name.".to_string(),
                            (_, n) => format!("{n} of these are RAW/JPEG pairs. Both files of each get the same name."),
                        }));
                    }
                    if self.has_picasa_data {
                        ui.add_space(4.0);
                        ui.label(note(format!(
                            "Picasa saved faces or a rotation for {} under the current name. PicCraft can't rename those in Picasa's own file, so they may no longer show.",
                            if count == 1 { "this photo" } else { "some of these photos" }
                        )));
                    }
                    if let Some(error) = &self.error {
                        ui.add_space(4.0);
                        ui.label(problem(error));
                    }
                    ui.add_space(10.0);
                    ui.allocate_ui_with_layout(row, right_to_left, |ui| {
                        let button =
                            egui::Button::new(egui::RichText::new("Rename").color(Color32::WHITE))
                                .fill(palette::ALIST_SELECTED)
                                .rounding(Rounding::same(4.0));
                        submit |= ui.add_enabled(plan.is_ok(), button).clicked();
                        cancel |= ui.button("Cancel").clicked();
                    });
                });
            });
        if cancel || !open {
            return RenameChoice::Cancel;
        }
        match plan {
            Ok(items) if submit => RenameChoice::Rename(items),
            _ => RenameChoice::KeepOpen,
        }
    }

    fn show_name_box(&mut self, ui: &mut egui::Ui, submit: &mut bool) {
        let mut output = egui::TextEdit::singleline(&mut self.name)
            .hint_text("Enter a name...")
            .desired_width(f32::INFINITY)
            .show(ui);
        if std::mem::take(&mut self.just_opened) {
            // Start with the whole name selected, so typing replaces it.
            let all = egui::text::CCursorRange::two(
                egui::text::CCursor::new(0),
                egui::text::CCursor::new(self.name.chars().count()),
            );
            output.state.cursor.set_char_range(Some(all));
            output.state.store(ui.ctx(), output.response.id);
            output.response.request_focus();
        }
        if output.response.changed() {
            self.error = None;
        }
        if output.response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            *submit = true;
            // Keeps the box ready for another try if the name can't be used.
            output.response.request_focus();
        }
    }
}
