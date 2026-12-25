//! The choices for Export as Web Page.

use crate::theme::palette;
use crate::web_page::{PageOptions, SIZES};
use egui::{Align2, Color32, RichText, Vec2};

pub struct WebPageDialog {
    /// In the order they appear on the page.
    pub keys: Vec<String>,
    pub options: PageOptions,
    /// How many of the photos have a caption.
    pub captioned: usize,
}

impl WebPageDialog {
    pub fn new(keys: Vec<String>, title: String, captioned: usize) -> Self {
        Self { keys, captioned, options: PageOptions { title, edge: SIZES[1], captions: true, names: false, dark: false } }
    }

    /// Returns whether to go on (true) or cancel, once chosen.
    pub fn show(&mut self, ctx: &egui::Context) -> Option<bool> {
        let mut answer = None;
        crate::ui::collage::dim_behind(ctx, "web_page_behind");
        egui::Window::new("web_page")
            .title_bar(false)
            .frame(crate::theme::window_frame(&ctx.style()))
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                ui.set_width(440.0);
                if crate::theme::window_title_bar(ui, "Export as Web Page") { answer = Some(false); }
                crate::theme::window_body(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 7.0;
                    let n = self.keys.len();
                    ui.label(format!("Makes a folder with a page of {n} photo{}. Open it from your computer, or put the folder on any web host.", if n == 1 { "" } else { "s" }));
                    ui.horizontal(|ui| {
                        ui.label("Title");
                        ui.add(egui::TextEdit::singleline(&mut self.options.title).char_limit(120).desired_width(360.0));
                    });
                    ui.horizontal(|ui| {
                        ui.label("Large photos").on_hover_text("The longest side of the photo that opens when one is clicked");
                        for edge in SIZES { ui.selectable_value(&mut self.options.edge, edge, format!("{edge} px")); }
                    });
                    ui.horizontal(|ui| {
                        ui.label("Background");
                        ui.selectable_value(&mut self.options.dark, false, "Light");
                        ui.selectable_value(&mut self.options.dark, true, "Dark");
                    });
                    ui.checkbox(&mut self.options.captions, format!("Show captions ({} of {n} have one)", self.captioned));
                    ui.checkbox(&mut self.options.names, "Show file names");
                    ui.label(RichText::new("The copies leave out camera details, tags and location. Alt text is included for screen readers. RAW files become JPEGs.")
                        .size(11.5).color(palette::TEXT_MUTED));
                    ui.horizontal(|ui| {
                        let ready = !self.options.title.trim().is_empty();
                        let go = egui::Button::new(RichText::new("Choose Folder...").color(Color32::WHITE)).fill(palette::ALIST_SELECTED);
                        if ui.add_enabled(ready, go).on_disabled_hover_text("Type a title first.").clicked() { answer = Some(true); }
                        if ui.button("Cancel").clicked() { answer = Some(false); }
                    });
                });
            });
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) { answer = Some(false); }
        answer
    }
}
