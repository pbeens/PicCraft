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
