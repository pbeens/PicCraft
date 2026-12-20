//! The Ignored Folders window: folder names PicCraft never looks inside, wherever they are.

use crate::scanner::{IgnoreRules, BUILT_IN_IGNORED};
use crate::theme::palette;
use egui::{Color32, Context, RichText, Vec2};

const TEXT: f32 = 14.0;

#[derive(Default)]
pub struct IgnoredFoldersDialog {
    pub open: bool,
    input: String,
    message: Option<String>,
    /// The names when the window was opened, to tell whether a rescan is needed at the end.
    before: Option<IgnoreRules>,
}

/// What the window asks the app to do.
#[derive(Debug, PartialEq, Eq)]
pub enum IgnoredFoldersChange {
    /// Save the edited names.
    Save,
    /// The window closed with different names than it opened with: use them and rescan.
    Rescan,
}

/// Adds what was typed to the user's names, or explains why it can't be.
fn add_name(rules: &mut IgnoreRules, typed: &str) -> Result<(), String> {
    let name = typed.trim().trim_matches('"').trim();
    if name.is_empty() {
        return Err("Type a folder name first.".into());
    }
    if name.contains(['/', '\\']) {
        return Err("Type only the folder's name, not where it is. To leave out one particular folder, right-click it in the sidebar and choose Exclude from Watch List.".into());
    }
    if name.chars().all(|c| c == '*') {
        return Err("That would ignore every folder.".into());
    }
    let lower = name.to_lowercase();
    if BUILT_IN_IGNORED.iter().any(|b| b.name == lower) {
        // Ticks it again if it was unticked.
        rules.allowed.retain(|a| a.to_lowercase() != lower);
        return Err(format!("\"{name}\" is ticked in the list below."));
    }
    if rules.added.iter().any(|a| a.to_lowercase() == lower) {
        return Err(format!("\"{name}\" is already in your list."));
    }
    rules.added.push(name.to_string());
    rules.added.sort_by_key(|a| a.to_lowercase());
    Ok(())
}

impl IgnoredFoldersDialog {
    /// Shows the window while it is open and edits `rules` in place.
    pub fn show(&mut self, ctx: &Context, rules: &mut IgnoreRules) -> Option<IgnoredFoldersChange> {
        if !self.open {
            return None;
        }
        let before = self.before.get_or_insert_with(|| rules.clone()).clone();
        let at_start = rules.clone();
        let mut open = true;
        let max_h = (ctx.screen_rect().height() - 40.0).max(300.0);

        egui::Window::new("Ignored Folders")
            .title_bar(false)
            .frame(crate::theme::window_frame(&ctx.style()))
            .collapsible(false)
            .resizable(false)
            .max_height(max_h)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(580.0);
                if crate::theme::window_title_bar(ui, "Ignored Folders") {
                    open = false;
                }
                // Leaves room for the title bar; everything below it scrolls in a short window.
                crate::theme::window_body(ui, |ui| {
                    ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
                    egui::ScrollArea::vertical()
                        .max_height(max_h - 60.0)
                        .min_scrolled_height(max_h - 60.0)
                        .show(ui, |ui| self.contents(ui, rules));
                });
            });

        let saved = (*rules != at_start).then_some(IgnoredFoldersChange::Save);
        if open {
            return saved;
        }
        *self = Self::default();
        if *rules != before {
            return Some(IgnoredFoldersChange::Rescan);
        }
        saved
    }

    fn contents(&mut self, ui: &mut egui::Ui, rules: &mut IgnoreRules) {
        let text = |s: &str| RichText::new(s).size(TEXT).color(palette::TEXT_PRIMARY);
        let heading = |s: &str| RichText::new(s).size(15.0).strong().color(palette::ALAYOUT_TITLE_TEXT);

        ui.label(text("PicCraft leaves out any folder with one of these names, and everything inside it, wherever it is in your watched folders. Nothing on disk changes."));
        ui.add_space(12.0);

        ui.label(heading("Your list"));
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let edit = ui.add(
                egui::TextEdit::singleline(&mut self.input)
                    .font(egui::FontId::proportional(TEXT))
                    .hint_text("Folder name, such as _thumbnails")
                    .desired_width(320.0),
            );
            let entered = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let add = egui::Button::new(RichText::new("Add").size(TEXT).color(Color32::WHITE))
                .fill(palette::ALIST_SELECTED);
            if ui.add(add).clicked() || entered {
                self.message = add_name(rules, &self.input).err();
                if self.message.is_none() {
                    self.input.clear();
                }
                edit.request_focus();
            }
        });
        if let Some(message) = &self.message {
            ui.label(RichText::new(message).size(TEXT).color(Color32::from_rgb(0xA0, 0x35, 0x2A)));
        }
        ui.label(text("Use * for any characters: *_thumbs matches 2024_thumbs."));
        ui.add_space(4.0);

        if rules.added.is_empty() {
            ui.label(RichText::new("You haven't added any names yet.").size(TEXT).italics().color(palette::TEXT_MUTED));
        }
        let mut remove = None;
        for (i, name) in rules.added.iter().enumerate() {
            egui::Frame::none()
                .fill(if i % 2 == 0 { Color32::WHITE } else { palette::ALIST_BG })
                .inner_margin(egui::Margin::symmetric(8.0, 4.0))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("Remove").clicked() {
                                remove = Some(i);
                            }
                            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                ui.add(egui::Label::new(text(name)).truncate());
                            });
                        });
                    });
                });
        }
        if let Some(i) = remove {
            rules.added.remove(i);
            self.message = None;
        }

        ui.add_space(14.0);
        ui.label(heading("Ignored to begin with"));
        ui.label(text("Untick a name if you keep photos in folders called that."));
        ui.add_space(4.0);
        egui::Grid::new("ignored_built_in")
            .num_columns(2)
            .striped(true)
            .min_col_width(150.0)
            .spacing(Vec2::new(24.0, 4.0))
            .show(ui, |ui| {
                for built_in in BUILT_IN_IGNORED {
                    let was = !rules.allowed.iter().any(|a| a.to_lowercase() == built_in.name);
                    let mut ignored = was;
                    ui.checkbox(&mut ignored, text(built_in.name));
                    ui.label(text(built_in.holds));
                    ui.end_row();
                    if ignored && !was {
                        rules.allowed.retain(|a| a.to_lowercase() != built_in.name);
                    } else if was && !ignored {
                        rules.allowed.push(built_in.name.to_string());
                    }
                }
            });

        ui.add_space(12.0);
        ui.label(text("The Recycle Bin, Windows' System Volume Information, and cache folders that programs mark with a CACHEDIR.TAG file are always left out."));
        ui.add_space(8.0);
        ui.label(text("PicCraft rescans your folders when you click Done.").strong());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_checked_before_they_are_added() {
        let mut rules = IgnoreRules::default();
        assert!(add_name(&mut rules, "  \"_Thumbnails\" ").is_ok());
        assert!(add_name(&mut rules, "*_thumbs").is_ok());
        assert_eq!(rules.added, ["*_thumbs", "_Thumbnails"]);
        for bad in ["", "  ", "*", "**", "D:\\Pictures\\x", "a/b", "_THUMBNAILS"] {
            assert!(add_name(&mut rules, bad).is_err(), "{bad:?} should be refused");
        }
        assert_eq!(rules.added.len(), 2);
    }

    #[test]
    fn typing_a_built_in_name_ticks_it_again() {
        let mut rules = IgnoreRules { added: Vec::new(), allowed: vec!["venv".into()] };
        assert!(add_name(&mut rules, "VENV").is_err());
        assert_eq!(rules, IgnoreRules::default());
    }
}
