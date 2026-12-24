pub mod cache_location_dialog;
pub mod file_conflict;
pub mod compare;
pub mod date_range;
pub mod delete_folder;
pub mod folder_manager;
pub mod ignored_folders;
pub mod library_view;
pub mod json_cleanup;
pub mod licences;
pub mod photo_viewer;
pub mod rename_dialog;
pub mod right_panel;
pub mod shortcuts;
pub mod slideshow;
pub mod tag_editor;
pub mod tree_panel;
pub mod tutorial;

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
