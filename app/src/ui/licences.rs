//! The **Licences** window, opened from the About box: PicCraft's own licence followed by the
//! third-party notices. Both are built into the program, so they match the running version.

use crate::theme::{self, palette};

const LICENSE: &str = include_str!("../../../LICENSE");
const NOTICES: &str = include_str!("../../../THIRD-PARTY-NOTICES.txt");

/// Longest line shown, in characters, so that nothing runs off the side of the window.
const LINE_CHARS: usize = 90;

/// Both texts as lines of one height each, so only the lines on screen need to be laid out.
fn lines() -> Vec<&'static str> {
    let rule = "==============================================================================";
    LICENSE
        .lines()
        .chain(["", rule, ""])
        .chain(NOTICES.lines())
        .flat_map(|line| wrap(line, LINE_CHARS))
        .collect()
}

/// Splits a long line at spaces. A word longer than `max` is split where it reaches `max`.
fn wrap(line: &str, max: usize) -> Vec<&str> {
    let mut rest = line.trim_end();
    let mut out = Vec::new();
    while let Some((limit, _)) = rest.char_indices().nth(max) {
        let cut = match rest[..=limit].rfind(' ') {
            Some(space) if !rest[..space].trim().is_empty() => space,
            _ => limit,
        };
        out.push(rest[..cut].trim_end());
        rest = rest[cut..].trim_start();
    }
    out.push(rest);
    out
}

/// Shows the window while `open` is true; its title bar closes it.
pub fn show_licences(ctx: &egui::Context, open: &mut bool) {
    if !*open {
        return;
    }
    let height = (ctx.screen_rect().height() - 140.0).clamp(160.0, 560.0);
    egui::Window::new("Licences")
        .title_bar(false)
        .frame(theme::window_frame(&ctx.style()))
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .show(ctx, |ui| {
            if theme::window_title_bar(ui, "Licences") {
                *open = false;
            }
            theme::window_body(ui, |ui| {
                ui.set_width(600.0);
                let lines = lines();
                let row_height = ui.text_style_height(&egui::TextStyle::Small);
                egui::ScrollArea::vertical()
                    .max_height(height)
                    .auto_shrink([false, false])
                    .show_rows(ui, row_height, lines.len(), |ui, rows| {
                        for line in &lines[rows] {
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(*line).small().color(palette::TEXT_MUTED),
                                )
                                .wrap_mode(egui::TextWrapMode::Extend),
                            );
                        }
                    });
            });
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_lines_wrap_without_losing_words() {
        assert_eq!(wrap("one two three", 8), ["one two", "three"]);
        assert_eq!(wrap("abcdefghij", 4), ["abcd", "efgh", "ij"]);
        assert_eq!(wrap("    indented", 20), ["    indented"]);
        assert_eq!(wrap("", 8), [""]);
        assert!(lines().iter().all(|l| l.chars().count() <= LINE_CHARS));
    }
}
