//! **Help > Reducing Noise...**: how Denoise RAW and the two noise sliders work together. The
//! website's edit page says the same.

use crate::theme::{self, palette};
use egui::RichText;

pub const TITLE: &str = "Reducing Noise";

const PARTS: &[(&str, &[&str])] = &[
    ("Three ways, which add up", &[
        "All three are in the Edit panel, under Detail. Each works on what the one before it has left.",
    ]),
    ("1. Denoise RAW", &[
        "For RAW files only. It measures the photo's own noise and takes it out of the sensor data, before colors are made, so it keeps the most detail.",
        "It is off until you click it, and then starts at 60. The number is how much of the cleaned picture is mixed in: at 60, some of the noise stays, for a natural look. At 100, all of the cleaned picture is used.",
    ]),
    ("2. Noise Reduction", &[
        "For any photo. It smooths the grain in the finished picture. After Denoise RAW it is a second round, which is often not needed and can soften fine detail.",
    ]),
    ("3. Color Noise Reduction", &[
        "For any photo. It takes out specks and blotches of color, and leaves the detail. About 25 is enough for most photos.",
    ]),
    ("What to try", &[
        "For a RAW, click Denoise RAW first. If too much noise is left, raise it towards 100 before you use the sliders. Then use them in small amounts, only for what is left.",
        "For a JPEG, start with Color Noise Reduction, then raise Noise Reduction until the grain no longer bothers you.",
        "Judge it in the small view under the sliders, which shows part of the photo at its actual size. Noise hardly shows when the whole photo is on screen.",
    ]),
];

/// Shows the window while `open` is true; its title bar closes it.
pub fn show(ctx: &egui::Context, open: &mut bool) {
    if !*open { return; }
    let height = (ctx.screen_rect().height() - 140.0).clamp(160.0, 620.0);
    egui::Window::new(TITLE)
        .title_bar(false)
        .frame(theme::window_frame(&ctx.style()))
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .show(ctx, |ui| {
            if theme::window_title_bar(ui, TITLE) { *open = false; }
            theme::window_body(ui, |ui| {
                ui.set_width(580.0);
                // A bar that can be seen, if the window is too low for all of it.
                ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
                egui::ScrollArea::vertical().max_height(height).auto_shrink([false, true]).show(ui, |ui| {
                    for (heading, lines) in PARTS {
                        ui.add_space(6.0);
                        ui.label(RichText::new(*heading).strong().color(palette::ALIST_SELECTED));
                        for line in *lines { ui.add(egui::Label::new(*line).wrap()); }
                    }
                });
            });
        });
}

/// What the Noise Reduction slider says when it is pointed at.
pub fn slider_hint(from_sensor: bool, denoised: bool) -> String {
    let mut hint = "Smooths the grain of dim or high-ISO photos. High amounts also soften fine detail.".to_string();
    if denoised {
        hint += "\nDenoise RAW is on, and this adds to it. Raise Denoise RAW first, because it keeps more detail. Use this only for noise that is left.";
    } else if from_sensor {
        hint += "\nFor this RAW, try Denoise RAW first. It keeps more detail.";
    }
    hint + "\nHelp > Reducing Noise says more."
}
