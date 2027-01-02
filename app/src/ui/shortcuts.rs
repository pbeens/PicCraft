//! The **Keyboard Shortcuts** and **Search Shortcuts** windows, opened from the Help menu.
//! Add a line here when a shortcut or search prefix is added or changed.

use crate::platform;
use crate::theme::{self, palette};

/// One group of shortcuts: its heading, then what to press and what it does.
type Section = (&'static str, &'static [(&'static str, &'static str)]);

const SEARCH_TEXT: f32 = 14.0;
const SEARCH_HEADING: f32 = 15.0;

/// Prefix rows for Help → Search Shortcuts...: (prefix, what it searches, example).
const SEARCH_PREFIXES: &[(&str, &str, &str)] = &[
    ("file:  (or filename:)", "File names", "file:IMG_0421"),
    ("folder:", "Folder names", "folder:vacation"),
    ("path:", "Full folder path", "path:2024/italy"),
    ("tag:  (or tags:)", "Tags, keywords, and people", "tag:waterfall"),
    ("people:  (or person:)", "People's names", "people:\"jane doe\""),
    ("caption:", "Captions", "caption:\"golden gate\""),
    ("alt:", "Alt text (descriptions)", "alt:\"red bridge\""),
    ("has:alt", "Photos with alt text", "has:alt"),
    ("missing:alt", "Photos without alt text", "missing:alt"),
    ("type:", "File type, extension, or raw for every RAW file", "type:raw"),
    ("date:", "Year, month, or day", "date:2024-07"),
    ("rating:", "That many stars or more, =3 for exactly 3, or none", "rating:4"),
    ("flag:", "picked, rejected, none, or not-rejected", "flag:picked"),
    ("is:virtual", "Virtual versions", "is:virtual"),
];

/// Multi-term and quoting examples for Help → Search Shortcuts...
const SEARCH_EXAMPLES: &[(&str, &str)] = &[
    ("tag:waterfall type:jpg", "JPEG photos tagged waterfall"),
    ("type:raw rating:4", "RAW files with 4 or more stars, from any camera"),
    ("caption:\"golden gate\"", "Captions containing the phrase \"golden gate\""),
    ("alt:\"red motorcycle\"", "Alt text containing \"red motorcycle\""),
    ("has:alt tag:trip", "Photos tagged trip that have alt text"),
    ("rating:4 flag:picked tag:trip", "Picked photos tagged trip with 4 or more stars"),
    ("missing:alt folder:2024", "Photos in a 2024 folder with no alt text"),
    ("people:andy date:2024-07", "Photos of Andy from July 2024"),
];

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
            ("H", "Hold in the Photo Tray"),
            ("E", "Edit the photo"),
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
            ("J", "Switch between the JPEG and the RAW of a pair"),
            ("E", "Open or close the Edit panel"),
            ("Tab", "Maximize the photo: hide the sidebars and filmstrip, or bring them back"),
            ("Drag", "Move around a zoomed photo"),
            ("Hold Space and drag", "Move around while an Edit tool is in use"),
            ("Esc", "Back to the thumbnails"),
        ],
    ),
    (
        "Edit panel",
        &[
            ("Ctrl+Z, Ctrl+Y", "Undo or redo an edit"),
            ("Ctrl+S", "Save the edited photo"),
            ("Alt at a Light slider", "Show clipping, where detail is lost"),
            ("Double-click a slider", "Put it back where it starts"),
            ("Enter", "Apply the crop"),
            ("\\", "Switch between the original and the edited photo"),
            ("Esc", "Leave the tool, effect or frame, then the panel"),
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
        "Review RAW/JPEG Pairs",
        &[
            ("Left, Right", "Previous or next pair"),
            ("X", "Mark the RAW for deletion, or remove the mark"),
            ("Delete", "Delete the RAW now"),
            ("+, -, scroll, or double-click", "Zoom both pictures"),
            ("F", "Fit the whole pictures"),
            ("Esc", "Close the review"),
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
                            ui.label(
                                egui::RichText::new(*heading)
                                    .strong()
                                    .color(palette::ALIST_SELECTED),
                            );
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

/// Shows the Search Shortcuts window while `open` is true; its title bar closes it.
pub fn show_search_shortcuts(ctx: &egui::Context, open: &mut bool) {
    if !*open {
        return;
    }
    let screen = ctx.screen_rect();
    let width = (screen.width() - 80.0).clamp(420.0, 660.0);
    let height = (screen.height() - 140.0).clamp(200.0, 640.0);
    egui::Window::new("Search Shortcuts")
        .title_bar(false)
        .frame(theme::window_frame(&ctx.style()))
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .show(ctx, |ui| {
            if theme::window_title_bar(ui, "Search Shortcuts") {
                *open = false;
            }
            theme::window_body(ui, |ui| {
                ui.set_width(width);
                ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
                egui::ScrollArea::vertical()
                    .max_height(height)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        let text = |s: &str| {
                            egui::RichText::new(s)
                                .size(SEARCH_TEXT)
                                .color(palette::TEXT_PRIMARY)
                        };
                        let heading = |s: &str| {
                            egui::RichText::new(s)
                                .size(SEARCH_HEADING)
                                .strong()
                                .color(palette::ALIST_SELECTED)
                        };
                        let code = |s: &str| {
                            egui::RichText::new(s)
                                .size(SEARCH_TEXT)
                                .monospace()
                                .strong()
                                .color(palette::TEXT_PRIMARY)
                        };

                        ui.label(text(
                            "Type a prefix directly before a word with no space. Combine terms to narrow results, and wrap phrases with spaces in double quotes.",
                        ));
                        ui.add_space(10.0);

                        ui.label(heading("Search prefixes"));
                        ui.add_space(4.0);
                        egui::Grid::new("search_shortcuts_prefixes")
                            .num_columns(3)
                            .striped(true)
                            .spacing([14.0, 6.0])
                            .show(ui, |ui| {
                                ui.label(egui::RichText::new("Prefix").size(SEARCH_TEXT).strong().color(palette::TEXT_MUTED));
                                ui.label(egui::RichText::new("Searches").size(SEARCH_TEXT).strong().color(palette::TEXT_MUTED));
                                ui.label(egui::RichText::new("Example").size(SEARCH_TEXT).strong().color(palette::TEXT_MUTED));
                                ui.end_row();
                                for (prefix, what, example) in SEARCH_PREFIXES {
                                    ui.label(code(prefix));
                                    ui.label(text(what));
                                    ui.label(egui::RichText::new(*example).size(SEARCH_TEXT).monospace().color(palette::TEXT_MUTED));
                                    ui.end_row();
                                }
                            });

                        ui.add_space(14.0);
                        ui.label(heading("Combining and quoting examples"));
                        ui.add_space(4.0);
                        egui::Grid::new("search_shortcuts_examples")
                            .num_columns(2)
                            .striped(true)
                            .spacing([14.0, 6.0])
                            .show(ui, |ui| {
                                for (query, meaning) in SEARCH_EXAMPLES {
                                    ui.label(code(query));
                                    ui.label(text(meaning));
                                    ui.end_row();
                                }
                            });
                    });
            });
        });
}
