pub mod cache_location_dialog;
pub mod file_conflict;
pub mod compare;
pub mod date_range;
pub mod delete_folder;
pub mod folder_manager;
pub mod ignored_folders;
pub mod import_dialog;
pub mod library_view;
pub mod json_cleanup;
pub mod licences;
pub mod caption_fonts;
pub mod paste_edits;
pub mod photo_editor;
pub mod kept_note;
pub mod nef_after;
pub mod nef_help;
pub mod noise_help;
pub mod noise_view;
pub mod photo_tray;
pub mod photo_viewer;
pub mod raw_review;
pub mod rename_dialog;
pub mod right_panel;
pub mod collage;
pub mod color_button;
pub mod edit_choice;
pub mod unsaved_edits;
pub mod map_pane;
pub mod web_page_dialog;
pub mod shortcuts;
pub mod slideshow;
pub mod tag_editor;
pub mod tree_panel;
pub mod tutorial;

/// Draws a photo's Pick or Reject flag and its stars in the top-left corner of a thumbnail.
/// Returns where they end, so that other labels can keep clear of them.
pub fn draw_photo_marks(
    painter: &egui::Painter,
    area: egui::Rect,
    rating: u8,
    flag: crate::tags::PhotoFlag,
) -> f32 {
    use crate::tags::PhotoFlag;
    use egui::{Align2, Color32, FontId, Pos2, Rect, Rounding, Vec2};
    let mut x = area.left() + 5.0;
    let mut end = area.left();
    let top = area.top() + 5.0;
    if flag != PhotoFlag::None {
        let (letter, color) = if flag == PhotoFlag::Picked {
            ("P", Color32::from_rgb(0x2E, 0x8B, 0x57))
        } else {
            ("X", Color32::from_rgb(0xB0, 0x3A, 0x33))
        };
        let chip = Rect::from_min_size(Pos2::new(x, top), Vec2::splat(15.0));
        painter.rect_filled(chip, Rounding::same(3.0), color);
        painter.text(chip.center(), Align2::CENTER_CENTER, letter, FontId::proportional(10.0), Color32::WHITE);
        end = chip.right();
        x += 18.0;
    }
    if rating > 0 {
        let chip = Rect::from_min_size(Pos2::new(x, top), Vec2::new(30.0, 15.0));
        painter.rect_filled(
            chip,
            Rounding::same(3.0),
            Color32::from_rgba_unmultiplied(0x1E, 0x20, 0x24, 200),
        );
        let star = Pos2::new(chip.left() + 8.5, chip.center().y);
        photo_viewer::paint_star(painter, star, 5.5, Color32::from_rgb(0xF2, 0xB7, 0x2D));
        painter.text(
            Pos2::new(chip.left() + 16.0, chip.center().y),
            Align2::LEFT_CENTER,
            rating.to_string(),
            FontId::proportional(10.0),
            Color32::WHITE,
        );
        end = chip.right();
    }
    end
}

/// Shows a compact animated loading badge over an image area while a sharper tier is prepared.
/// When no fallback image is available, the badge sits in the center; otherwise it sits above
/// the bottom caption area without obscuring the caption or main subject.
pub fn draw_loading_badge(
    painter: &egui::Painter,
    area: egui::Rect,
    label: &str,
    centered: bool,
    time: f64,
) {
    let font = egui::FontId::proportional(11.5);
    let text = painter.layout_no_wrap(label.to_owned(), font, egui::Color32::WHITE);
    let badge_size = text.size() + egui::vec2(33.0, 10.0);
    let min = if centered {
        area.center() - badge_size * 0.5
    } else {
        egui::pos2(area.center().x - badge_size.x * 0.5, area.bottom() - badge_size.y - 52.0)
    };
    let badge = egui::Rect::from_min_size(min, badge_size).intersect(area);
    painter.rect_filled(
        badge,
        egui::Rounding::same(5.0),
        egui::Color32::from_rgba_unmultiplied(0x18, 0x1A, 0x1E, 220),
    );
    let center = egui::pos2(badge.left() + 12.0, badge.center().y);
    let phase = (time * 5.0).rem_euclid(3.0);
    for i in 0..3 {
        let distance = (phase - i as f64).abs().min(3.0 - (phase - i as f64).abs());
        let alpha = (255.0 - distance * 145.0) as u8;
        painter.circle_filled(
            egui::pos2(center.x + i as f32 * 4.5, center.y),
            1.7,
            egui::Color32::from_white_alpha(alpha),
        );
    }
    painter.galley(egui::pos2(badge.left() + 25.0, badge.center().y - text.size().y * 0.5), text, egui::Color32::WHITE);
}

/// Writes why a photo can't be shown in the middle of `area`, on as many lines as it needs.
pub fn draw_failure_label(
    painter: &egui::Painter,
    area: egui::Rect,
    reason: &str,
    size: f32,
    color: egui::Color32,
) {
    let mut job = egui::text::LayoutJob::simple(
        crate::disk_cache::failure_label(reason).to_string(),
        egui::FontId::proportional(size),
        color,
        area.width(),
    );
    job.halign = egui::Align::Center;
    let galley = painter.layout_job(job);
    let top = area.center().y - galley.size().y / 2.0;
    painter.with_clip_rect(area.intersect(painter.clip_rect())).galley(egui::pos2(area.center().x, top), galley, color);
}
