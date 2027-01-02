//! RAW display preferences are keyed by extension, independent of pairing and scan scope.
use crate::model::{AppConfig, ConvertedNef, PhotoItem, PhotoSource};
use crate::scanner::{raw_format, RAW_EXTENSIONS};
use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use std::sync::Arc;

#[derive(Clone, Default, Debug)]
pub struct CameraPreviews(Arc<HashSet<&'static str>>, Option<bool>);

impl CameraPreviews {
    pub fn from_config(config: &AppConfig) -> Self {
        let enabled = RAW_EXTENSIONS
            .iter()
            .copied()
            .filter(|&format| {
                config.raw_camera_previews.get(format).copied().unwrap_or(
                    config.use_embedded_raw_previews || (format == "NEF" && config.embedded_nef),
                )
            })
            .collect();
        Self(Arc::new(enabled), None)
    }

    /// The same settings, but one photo starts from the camera's picture (`true`) or the sensor data.
    pub fn starting_from(&self, camera: Option<bool>) -> Self {
        Self(self.0.clone(), camera)
    }

    /// The camera's picture was asked for by name, whatever its size.
    pub fn camera_chosen(&self) -> bool {
        self.1 == Some(true)
    }

    pub fn enabled(&self, path: &Path) -> bool {
        self.1.unwrap_or_else(|| raw_format(path).is_some_and(|fmt| self.0.contains(fmt)))
    }
}

struct Row {
    count: usize,
    camera: bool,
    original: bool,
}

pub struct Dialog {
    rows: BTreeMap<&'static str, Row>,
    /// What to do with converted NEFs; `None` asks each time. Then what it was.
    after: [Option<ConvertedNef>; 2],
}

impl Dialog {
    pub fn open<'a>(config: &AppConfig, photos: impl Iterator<Item = &'a PhotoItem>) -> Self {
        let prefs = CameraPreviews::from_config(config);
        let mut rows = BTreeMap::new();
        for photo in photos {
            let PhotoSource::Disk(path) = &photo.source;
            if let Some(format) = raw_format(path) {
                let camera = prefs.0.contains(format);
                rows.entry(format)
                    .or_insert(Row {
                        count: 0,
                        camera,
                        original: camera,
                    })
                    .count += 1;
            }
        }
        let after = config.converted_nef_always.then_some(config.converted_nef);
        Self { rows, after: [after; 2] }
    }

    fn changes(&self) -> impl Iterator<Item = (&'static str, bool, usize)> + '_ {
        self.rows
            .iter()
            .filter(|(_, row)| row.camera != row.original)
            .map(|(&format, row)| (format, row.camera, row.count))
    }

    pub fn apply<'a>(
        &self,
        config: &mut AppConfig,
        photos: impl Iterator<Item = &'a PhotoItem>,
    ) -> Vec<&'a PhotoItem> {
        if self.after[0] != self.after[1] {
            config.converted_nef_always = self.after[0].is_some();
            config.converted_nef = self.after[0].unwrap_or(config.converted_nef);
        }
        let mut changed = HashSet::new();
        for (format, camera, _) in self.changes() {
            config.raw_camera_previews.insert(format.into(), camera);
            changed.insert(format);
        }
        if changed.is_empty() {
            return Vec::new();
        }
        photos
            .filter(|photo| {
                let PhotoSource::Disk(path) = &photo.source;
                raw_format(path).is_some_and(|format| changed.contains(format))
            })
            .collect()
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Option<bool> {
        let mut decision = None;
        egui::Window::new("RAW Settings")
            .title_bar(false).collapsible(false).resizable(false)
            .frame(crate::theme::window_frame(&ctx.style()))
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                if crate::theme::window_title_bar(ui, "RAW Settings") {
                    decision = Some(self.changes().next().is_some() || self.after[0] != self.after[1]);
                }
                if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    decision = Some(false);
                }
                crate::theme::window_body(ui, |ui| {
                    ui.set_width(440.0);
                    ui.strong("Thumbnails and viewer previews");
                    if self.rows.is_empty() {
                        ui.label("No RAW files are indexed yet. Right-click a folder and choose Scan for RAW.");
                        if ui.button("Close").clicked() { decision = Some(false); }
                        return;
                    }
                    ui.label("Camera uses the embedded preview, including film recipes. Sensor renders the RAW data without the camera recipe.");
                    ui.add_space(6.0);
                    egui::ScrollArea::vertical().max_height(270.0).show(ui, |ui| {
                        egui::Grid::new("raw_format_choices").striped(true)
                            .spacing([22.0, 8.0]).show(ui, |ui| {
                            ui.strong("Format");
                            ui.strong("Files");
                            ui.strong("Preview source");
                            ui.end_row();
                            for (&format, row) in &mut self.rows {
                                ui.strong(match format {
                                    "NEF" => "NEF (Nikon)",
                                    "NRW" => "NRW (Nikon)",
                                    _ => format,
                                });
                                ui.label(row.count.to_string());
                                ui.horizontal(|ui| {
                                    ui.radio_value(&mut row.camera, true, "Camera");
                                    ui.radio_value(&mut row.camera, false, "Sensor");
                                });
                                ui.end_row();
                            }
                        });
                    });
                    if self.rows.contains_key("NEF") {
                        ui.small("Nikon High Efficiency NEFs use the camera preview when sensor decoding is unavailable.");
                        ui.add_space(4.0);
                        ui.strong("After converting a NEF to DNG");
                        let label = |after: Option<ConvertedNef>| after.map_or("Ask what to do with the NEF", ConvertedNef::label);
                        egui::ComboBox::from_id_salt("converted_nef").width(300.0).selected_text(label(self.after[0])).show_ui(ui, |ui| {
                            for after in std::iter::once(None).chain(ConvertedNef::ALL.map(Some)) {
                                ui.selectable_value(&mut self.after[0], after, label(after));
                            }
                        });
                    }
                    ui.separator();
                    let affected: usize = self.changes().map(|(_,_,n)| n).sum();
                    ui.horizontal(|ui| {
                        if ui.add_enabled(affected > 0 || self.after[0] != self.after[1], egui::Button::new("Apply")).clicked() {
                            decision = Some(true);
                        }
                        if ui.button("Cancel").clicked() { decision = Some(false); }
                        if affected > 0 {
                            ui.label(format!("Refresh {affected} preview{}", if affected == 1 { "" } else { "s" }));
                        }
                    });
                });
            });
        decision
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(name: &str) -> PhotoItem {
        PhotoItem {
            key: name.into(),
            filename: name.into(),
            folder_name: "Pictures".into(),
            folder_key: "Pictures".into(),
            source: PhotoSource::Disk(name.into()),
            file_size: 10,
            modified_secs: 1,
            format_label: String::new(),
            dimensions: None,
        }
    }

    #[test]
    fn what_happens_to_converted_nefs_is_saved_and_old_settings_still_ask() {
        let mut config = AppConfig::default();
        let plain = serde_json::to_string(&config).unwrap();
        assert!(!plain.contains("converted_nef"), "nothing is added until something is chosen");
        let photos = [item("a.NEF")];
        let mut dialog = Dialog::open(&config, photos.iter());
        dialog.after[0] = Some(ConvertedNef::Trash);
        assert!(dialog.apply(&mut config, photos.iter()).is_empty(), "no picture changes");
        let read: AppConfig = serde_json::from_str(&serde_json::to_string(&config).unwrap()).unwrap();
        assert_eq!((read.converted_nef, read.converted_nef_always), (ConvertedNef::Trash, true));
        // Asking again keeps the last choice as the one to start from.
        let mut dialog = Dialog::open(&config, photos.iter());
        dialog.after[0] = None;
        dialog.apply(&mut config, photos.iter());
        assert_eq!((config.converted_nef, config.converted_nef_always), (ConvertedNef::Trash, false));
        let old: AppConfig = serde_json::from_str(&plain).unwrap();
        assert_eq!((old.converted_nef, old.converted_nef_always), (ConvertedNef::Keep, false));
    }

    #[test]
    fn raw_settings_group_formats_and_refresh_only_changed_files() {
        let mut config = AppConfig::default();
        let photos = ["one.NEF", "one.jpg", "two.dNg", "three.nef", "four.ARW"].map(item);
        let mut dialog = Dialog::open(&config, photos.iter());
        assert_eq!(
            dialog.rows.keys().copied().collect::<Vec<_>>(),
            ["ARW", "DNG", "NEF"]
        );
        assert_eq!(dialog.rows["NEF"].count, 2);
        assert!(dialog.apply(&mut config, photos.iter()).is_empty());
        dialog.rows.get_mut("NEF").unwrap().camera = true;
        let targets = dialog.apply(&mut config, photos.iter());
        assert_eq!(
            targets
                .iter()
                .map(|p| p.filename.as_str())
                .collect::<Vec<_>>(),
            ["one.NEF", "three.nef"]
        );
        let saved = serde_json::to_string(&config).unwrap();
        let reopened: AppConfig = serde_json::from_str(&saved).unwrap();
        let prefs = CameraPreviews::from_config(&reopened);
        assert!(prefs.enabled(Path::new("photo.nef")));
        assert!(!prefs.enabled(Path::new("photo.DNG")));
        assert!(!prefs.enabled(Path::new("photo.arw")));
        assert!(!prefs.enabled(Path::new("photo.jpg")));
        assert_eq!(
            crate::library_inventory::settings_key(&reopened),
            crate::library_inventory::settings_key(&AppConfig::default())
        );
    }

    #[test]
    fn raw_settings_honor_legacy_choices_and_preserve_absent_formats() {
        let mut config = AppConfig {
            embedded_nef: true,
            ..Default::default()
        };
        let photos = ["a.nef", "b.dng"].map(item);
        let dialog = Dialog::open(&config, photos.iter());
        assert!(dialog.rows["NEF"].camera);
        assert!(!dialog.rows["DNG"].camera);
        config.use_embedded_raw_previews = true;
        config.raw_camera_previews.insert("RAF".into(), false);
        let mut dialog = Dialog::open(&config, photos.iter());
        assert!(dialog.rows["DNG"].camera);
        dialog.rows.get_mut("DNG").unwrap().camera = false;
        assert_eq!(dialog.apply(&mut config, photos.iter()).len(), 1);
        let prefs = CameraPreviews::from_config(&config);
        assert!(!prefs.enabled(Path::new("b.dng")));
        assert!(!prefs.enabled(Path::new("c.raf")));
        assert!(prefs.enabled(Path::new("a.nef")));
    }

    #[test]
    fn raw_settings_escape_discards_draft_and_empty_libraries_open_safely() {
        let ctx = egui::Context::default();
        let config = AppConfig::default();
        let photos = [item("one.nef")];
        for rows in [&photos[..], &photos[..0]] {
            let mut dialog = Dialog::open(&config, rows.iter());
            if let Some(row) = dialog.rows.get_mut("NEF") {
                row.camera = true;
            }
            let mut input = egui::RawInput::default();
            input.events.push(egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Default::default(),
            });
            let _ = ctx.run(input, |ctx| assert_eq!(dialog.show(ctx), Some(false)));
        }
        assert!(config.raw_camera_previews.is_empty());
    }
}
