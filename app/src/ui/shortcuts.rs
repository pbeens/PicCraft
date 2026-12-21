//! The **Keyboard Shortcuts** window, opened from the Help menu: every shortcut and mouse
//! gesture, grouped by where it works. Add a line here when a shortcut is added or changed.

use crate::platform;
use crate::theme::{self, palette};

/// One group of shortcuts: its heading, then what to press and what it does.
type Section = (&'static str, &'static [(&'static str, &'static str)]);

/// Written with Windows key names; a Mac shows its own (see `platform::keys`).
const SECTIONS: &[Section] = &[
    (
        "Thumbnails and list",
        &[
            ("Arrow keys", "Move to another photo"),
            ("Home, End", "Go to the first or last photo"),
            ("Page Up, Page Down", "Move a screenful"),
            ("Enter, or double-click", "Open the photo"),
            ("Ctrl+scroll, or pinch", "Make thumbnails larger or smaller"),
        ],
    ),
    (
        "Selecting",
        &[
            ("Ctrl+click", "Add or remove one photo"),
            ("Shift+click, Shift+arrow keys", "Select a range"),
            ("Drag across empty space", "Select with a box (thumbnails)"),
            ("Ctrl+A", "Select all"),
            ("Ctrl+D, or Esc", "Clear the selection"),
        ],
    ),
    (
        "Organizing",
        &[
            ("1 to 5", "Give stars"),
            ("0", "Remove stars"),
            ("P", "Pick"),
            ("X", "Reject"),
            ("U", "Remove the pick or reject flag"),
            ("F2", "Rename"),
            ("Delete, or Ctrl+Backspace", "Move to the Trash or Recycle Bin"),
            ("Ctrl+Z", "Undo the last photo move"),
        ],
    ),
    (
        "Window size",
        &[
            ("Ctrl and +, or Ctrl and -", "Make everything larger or smaller"),
            ("Ctrl+0", "Back to 100%"),
        ],
    ),
    (
        "Photo Viewer",
        &[
            ("Left, Right", "Previous or next photo"),
            ("+, -, or scroll", "Zoom"),
            ("F", "Fit the window"),
            ("Z, or Ctrl+1", "Full size (1:1)"),
            ("Double-click", "Switch between fit and full size"),
            ("Drag", "Move around a zoomed photo"),
            ("Esc", "Back to the thumbnails"),
        ],
    ),
    (
        "Compare",
        &[
            ("C", "Compare the selected photos, or close Compare"),
            ("+, -, scroll, or double-click", "Zoom all the photos"),
            ("Drag", "Move all the photos"),
            ("F", "Fit the whole photos"),
            ("Click, or Left, Right", "Select a photo"),
            ("1 to 5, or 0", "Give stars, or remove them"),
            ("P, X, U", "Pick, reject or unflag"),
            ("Esc", "Close Compare"),
        ],
    ),
    (
        "Slideshow",
        &[
            ("Space", "Pause or play"),
            ("Left, Right", "Previous or next photo"),
            ("Esc, or double-click", "End the slideshow"),
        ],
    ),
    (
        "Search",
        &[
            ("Ctrl+F", "Go to the search box"),
            ("Ctrl+Shift+F", "Show or hide Search Options"),
            ("Alt+Down", "Search Options, from the search box"),
        ],
    ),
];

/// Shows the window while `open` is true; its title bar closes it.
pub fn show_shortcuts(ctx: &egui::Context, open: &mut bool) {
    if !*open {
        return;
    }
    let height = (ctx.screen_rect().height() - 140.0).clamp(160.0, 620.0);
    egui::Window::new("Keyboard Shortcuts")
        .title_bar(false)
        .frame(theme::window_frame(&ctx.style()))
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .show(ctx, |ui| {
            if theme::window_title_bar(ui, "Keyboard Shortcuts") {
                *open = false;
            }
            theme::window_body(ui, |ui| {
                ui.set_width(470.0);
                egui::ScrollArea::vertical()
                    .max_height(height)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        for (heading, rows) in SECTIONS {
                            ui.add_space(6.0);
                            ui.label(egui::RichText::new(*heading).strong().color(palette::ALIST_SELECTED));
                            egui::Grid::new(*heading)
                                .num_columns(2)
                                .striped(true)
                                .min_col_width(190.0)
                                .show(ui, |ui| {
                                    for (keys, does) in *rows {
                                        ui.label(egui::RichText::new(platform::keys(keys)).strong());
                                        ui.label(*does);
                                        ui.end_row();
                                    }
                                });
                        }
                    });
            });
        });
}
