use crate::model::{format_bytes, PhotoItem, PhotoSource};
use crate::tags::{AutocompleteSuggestion, SelectionTagState, TagRecommendation};
use crate::theme::palette;
use crate::ui::tag_editor::{
    show_recommended_tags_body, show_tags_panel_body, TagEditAction, TagEditorUiState,
};
use crate::ui::tree_panel::{draw_minimizable_section_header, draw_vertical_splitter};
use egui::{Color32, Pos2, Rounding, Sense, Stroke, Ui, Vec2};

pub const RIGHT_PANEL_MIN_WIDTH: f32 = 220.0;
pub const RIGHT_PANEL_MAX_WIDTH: f32 = 420.0;
const DOCKED_RAIL_WIDTH: f32 = 24.0;

pub struct SinglePhotoInfo<'a> {
    pub photo: &'a PhotoItem,
    pub dimensions_label: String,
    pub date_taken: Option<String>,
    /// Camera make and model from EXIF, when the file has them.
    pub camera: Option<String>,
    pub display_tier_label: Option<String>,
    /// Stored caption for the photo (empty when none).
    pub caption: String,
}

/// Text buffer for the caption editor; `key` is the photo the buffer belongs to.
#[derive(Debug, Default)]
pub struct CaptionEditState {
    pub key: String,
    pub text: String,
}

pub struct RightPanelState<'a> {
    pub id_prefix: &'a str,
    pub panel_open: &'a mut bool,
    pub panel_width: &'a mut f32,
    pub info_expanded: &'a mut bool,
    pub tags_expanded: &'a mut bool,
    pub recs_expanded: &'a mut bool,
    pub info_height: &'a mut f32,
    pub recs_height: &'a mut f32,

    pub selected_count: usize,
    pub selected_total_bytes: u64,
    pub single_info: Option<SinglePhotoInfo<'a>>,
    pub selection_tags: &'a [SelectionTagState],
    pub autocomplete_suggestions: &'a [AutocompleteSuggestion],
    pub recommendations: &'a [TagRecommendation],
    pub tag_editor_ui: &'a mut TagEditorUiState,
    pub caption_edit: &'a mut CaptionEditState,
    /// Pinned albums (newest first) for the one-click "Add to Albums" section.
    pub pinned_albums: &'a [crate::albums::AlbumSummary],
}

#[derive(Debug, Default)]
pub struct RightPanelOutcome {
    pub tag_action: Option<TagEditAction>,
    /// `(photo key, new caption)` when the user finished editing a caption.
    pub caption_commit: Option<(String, String)>,
    pub layout_changed: bool,
    /// Photo key whose Location was clicked, to show it in the system file manager.
    pub reveal_photo: Option<String>,
    /// Album id the user clicked in the "Add to Albums" section.
    pub add_to_album: Option<String>,
}

/// Renders the collapsible, dockable right inspector panel shared across Library View and Photo
/// Viewer. When collapsed, docks cleanly as a slim 24px edge rail flush against the right edge.
/// When open, displays individually minimizable & resizable `PHOTO INFO`, `TAGS`, and
/// `RECOMMENDED TAGS` sections matching the left sidebar chrome.
pub fn show_right_panel(
    ctx: &egui::Context,
    state: &mut RightPanelState<'_>,
) -> RightPanelOutcome {
    let mut outcome = RightPanelOutcome::default();

    if !*state.panel_open {
        // Slim docked rail pinned all the way to the right edge so the user can reopen in one click.
        egui::SidePanel::right("right_inspector_rail")
            .resizable(false)
            .exact_width(DOCKED_RAIL_WIDTH)
            .frame(
                egui::Frame::none()
                    .fill(palette::ALIST_BG)
                    .stroke(Stroke::new(1.0_f32, palette::BORDER_LIGHT)),
            )
            .show(ctx, |ui| {
                let rail_rect = ui.available_rect_before_wrap();
                let resp = ui.allocate_rect(rail_rect, Sense::click());
                let hovered = resp.hovered();
                let painter = ui.painter();
                if hovered {
                    painter.rect_filled(rail_rect, Rounding::ZERO, palette::ALIST_HOVER_SOFT);
                }

                // Draw crisp vector `<<` restore chevron icon near the top of the docked rail
                let icon_col = if hovered {
                    palette::ALIST_SELECTED
                } else {
                    palette::ALAYOUT_TITLE_TEXT
                };
                let cx = rail_rect.center().x;
                let cy = rail_rect.top() + 18.0;
                for dx in [-3.0_f32, 2.5_f32] {
                    painter.line_segment(
                        [Pos2::new(cx + dx + 3.0, cy - 4.0), Pos2::new(cx + dx - 1.5, cy)],
                        Stroke::new(1.6_f32, icon_col),
                    );
                    painter.line_segment(
                        [Pos2::new(cx + dx - 1.5, cy), Pos2::new(cx + dx + 3.0, cy + 4.0)],
                        Stroke::new(1.6_f32, icon_col),
                    );
                }

                // Subtle vertical dots grip indicator in the middle of the rail
                let mid_y = rail_rect.center().y;
                for dy in [-8.0_f32, 0.0, 8.0] {
                    painter.circle_filled(
                        Pos2::new(cx, mid_y + dy),
                        1.5,
                        if hovered {
                            palette::ALIST_SELECTED
                        } else {
                            Color32::from_rgb(0xB4, 0xB0, 0xA8)
                        },
                    );
                }

                if resp
                    .on_hover_text("Expand Right Panel (Photo Info & Tags)")
                    .clicked()
                {
                    *state.panel_open = true;
                    outcome.layout_changed = true;
                }
            });
        return outcome;
    }

    let clamped_w = state
        .panel_width
        .clamp(RIGHT_PANEL_MIN_WIDTH, RIGHT_PANEL_MAX_WIDTH);

    let panel_resp = egui::SidePanel::right("right_inspector_panel")
        .resizable(true)
        .default_width(clamped_w)
        .width_range(RIGHT_PANEL_MIN_WIDTH..=RIGHT_PANEL_MAX_WIDTH)
        .frame(
            egui::Frame::none()
                .fill(palette::ALIST_BG)
                .stroke(Stroke::new(1.0_f32, palette::BORDER_LIGHT)),
        )
        .show(ctx, |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(4.0, 2.0);

            // Top Inspector header bar with non-overlapping "Dock / Collapse to right edge" (`>>`) button
            egui::Frame::none()
                .fill(palette::ALIST_BG)
                .inner_margin(egui::Margin::symmetric(8.0, 4.0))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("Inspector")
                                .size(13.0)
                                .color(palette::ALAYOUT_TITLE_TEXT),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let (collapse_rect, collapse_resp) =
                                ui.allocate_exact_size(Vec2::new(24.0, 20.0), Sense::click());
                            {
                                let p = ui.painter();
                                if collapse_resp.hovered() {
                                    p.rect_filled(
                                        collapse_rect,
                                        Rounding::same(3.0),
                                        palette::ALIST_HOVER_SOFT,
                                    );
                                }
                                let col = if collapse_resp.hovered() {
                                    palette::ALIST_SELECTED
                                } else {
                                    palette::ALAYOUT_TITLE_TEXT
                                };
                                let c = collapse_rect.center();
                                for dx in [-3.0_f32, 2.5_f32] {
                                    p.line_segment(
                                        [
                                            Pos2::new(c.x + dx - 1.5, c.y - 3.5),
                                            Pos2::new(c.x + dx + 2.5, c.y),
                                        ],
                                        Stroke::new(1.5_f32, col),
                                    );
                                    p.line_segment(
                                        [
                                            Pos2::new(c.x + dx + 2.5, c.y),
                                            Pos2::new(c.x + dx - 1.5, c.y + 3.5),
                                        ],
                                        Stroke::new(1.5_f32, col),
                                    );
                                }
                            }
                            if collapse_resp
                                .on_hover_text("Collapse panel and dock to right edge")
                                .clicked()
                            {
                                *state.panel_open = false;
                                outcome.layout_changed = true;
                            }
                        });
                    });
                });
            let sep_rect = ui
                .allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover())
                .0;
            ui.painter().line_segment(
                [sep_rect.left_center(), sep_rect.right_center()],
                Stroke::new(1.0_f32, palette::BORDER_LIGHT),
            );

            // Compute balanced vertical heights for PHOTO INFO, TAGS, and RECOMMENDED TAGS
            const MIN_INFO_H: f32 = 56.0;
            const MIN_TAGS_H: f32 = 84.0;
            const MIN_RECS_H: f32 = 56.0;

            let info_open = *state.info_expanded;
            let tags_open = *state.tags_expanded;
            let recs_open = *state.recs_expanded;

            // Fixed vertical chrome: 3 section headers (3 * 23) + 2 splitters (2 * 8) + minor gaps
            // ADD TO ALBUMS section sits at the bottom with a short list of its own.
            let albums_open_id = egui::Id::new((state.id_prefix, "right_albums_open"));
            let albums_open: bool =
                ui.ctx().data_mut(|d| *d.get_persisted_mut_or(albums_open_id, true));
            let album_rows = state.pinned_albums.len().clamp(1, 6) as f32;
            let albums_list_h = album_rows * 24.0 + 12.0;
            let albums_chrome = 23.0 + if albums_open { albums_list_h } else { 0.0 };
            let chrome_h = 3.0 * 23.0 + 2.0 * 8.0 + 14.0 + albums_chrome;
            let avail_h = ui.available_height();
            let distributable = (avail_h - chrome_h).max(60.0);

            let (info_h, tags_h, recs_h, max_info_h, max_recs_h) =
                match (info_open, tags_open, recs_open) {
                    (true, true, true) => {
                        let max_i = (distributable - MIN_TAGS_H - MIN_RECS_H).max(MIN_INFO_H);
                        let i = state.info_height.clamp(MIN_INFO_H, max_i);
                        let max_r = (distributable - MIN_TAGS_H - i).max(MIN_RECS_H);
                        let r = state.recs_height.clamp(MIN_RECS_H, max_r);
                        let t = (distributable - i - r).max(MIN_TAGS_H);
                        (i, t, r, max_i, max_r)
                    }
                    (true, true, false) => {
                        let max_i = (distributable - MIN_TAGS_H).max(MIN_INFO_H);
                        let i = state.info_height.clamp(MIN_INFO_H, max_i);
                        let t = (distributable - i).max(MIN_TAGS_H);
                        (i, t, 0.0, max_i, MIN_RECS_H)
                    }
                    (true, false, true) => {
                        let max_i = (distributable - MIN_RECS_H).max(MIN_INFO_H);
                        let i = state.info_height.clamp(MIN_INFO_H, max_i);
                        let r = (distributable - i).max(MIN_RECS_H);
                        (i, 0.0, r, max_i, (distributable - MIN_INFO_H).max(MIN_RECS_H))
                    }
                    (false, true, true) => {
                        let max_r = (distributable - MIN_TAGS_H).max(MIN_RECS_H);
                        let r = state.recs_height.clamp(MIN_RECS_H, max_r);
                        let t = (distributable - r).max(MIN_TAGS_H);
                        (0.0, t, r, MIN_INFO_H, max_r)
                    }
                    (true, false, false) => {
                        let i = distributable.max(MIN_INFO_H);
                        (i, 0.0, 0.0, i, MIN_RECS_H)
                    }
                    (false, true, false) => (0.0, distributable.max(MIN_TAGS_H), 0.0, MIN_INFO_H, MIN_RECS_H),
                    (false, false, true) => {
                        let r = distributable.max(MIN_RECS_H);
                        (0.0, 0.0, r, MIN_INFO_H, r)
                    }
                    (false, false, false) => (0.0, 0.0, 0.0, MIN_INFO_H, MIN_RECS_H),
                };

            // 1. PHOTO INFO collapsible section
            let info_badge = if state.selected_count > 1 {
                Some(format!("{}", state.selected_count))
            } else {
                None
            };
            if draw_minimizable_section_header(
                ui,
                "PHOTO INFO",
                info_badge.as_deref(),
                *state.info_expanded,
            ) {
                *state.info_expanded = !*state.info_expanded;
                outcome.layout_changed = true;
            }

            if *state.info_expanded {
                egui::ScrollArea::vertical()
                    .id_salt((state.id_prefix, "right_info_scroll"))
                    .min_scrolled_height(info_h)
                    .max_height(info_h)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        egui::Frame::none()
                            .inner_margin(egui::Margin::symmetric(10.0, 6.0))
                            .show(ui, |ui| {
                                render_photo_info_body(
                                    ui,
                                    state.selected_count,
                                    state.selected_total_bytes,
                                    state.single_info.as_ref(),
                                    state.caption_edit,
                                    &mut outcome.caption_commit,
                                    &mut outcome.reveal_photo,
                                );
                            });
                    });
            }

            // Draggable vertical splitter between PHOTO INFO and TAGS
            let (info_drag_y, info_drag_stopped) = draw_vertical_splitter(
                ui,
                "right_info_splitter",
                "Drag up or down to resize Photo Info",
            );
            if info_drag_y.abs() > 0.0 {
                if !*state.info_expanded && info_drag_y > 2.0 {
                    *state.info_expanded = true;
                    *state.info_height = MIN_INFO_H;
                }
                if *state.info_expanded {
                    *state.info_height =
                        (*state.info_height + info_drag_y).clamp(MIN_INFO_H, max_info_h);
                }
            }
            if info_drag_stopped {
                outcome.layout_changed = true;
            }

            // 2. TAGS collapsible section
            let tags_badge = state.selection_tags.len().to_string();
            if draw_minimizable_section_header(
                ui,
                "TAGS",
                Some(&tags_badge),
                *state.tags_expanded,
            ) {
                *state.tags_expanded = !*state.tags_expanded;
                outcome.layout_changed = true;
            }

            if *state.tags_expanded {
                egui::ScrollArea::vertical()
                    .id_salt((state.id_prefix, "right_tags_scroll"))
                    .min_scrolled_height(tags_h)
                    .max_height(tags_h)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        egui::Frame::none()
                            .inner_margin(egui::Margin::symmetric(10.0, 6.0))
                            .show(ui, |ui| {
                                if let Some(act) = show_tags_panel_body(
                                    ui,
                                    state.id_prefix,
                                    state.selected_count,
                                    state.selection_tags,
                                    state.autocomplete_suggestions,
                                    state.tag_editor_ui,
                                ) {
                                    outcome.tag_action = Some(act);
                                }
                            });
                    });
            }

            // Draggable vertical splitter between TAGS and RECOMMENDED TAGS
            let (recs_drag_y, recs_drag_stopped) = draw_vertical_splitter(
                ui,
                "right_recs_splitter",
                "Drag up or down to resize Recommended Tags",
            );
            if recs_drag_y.abs() > 0.0 {
                if !*state.recs_expanded && recs_drag_y < -2.0 {
                    *state.recs_expanded = true;
                    *state.recs_height = MIN_RECS_H;
                }
                if *state.recs_expanded {
                    *state.recs_height =
                        (*state.recs_height - recs_drag_y).clamp(MIN_RECS_H, max_recs_h);
                }
            }
            if recs_drag_stopped {
                outcome.layout_changed = true;
            }

            // 3. RECOMMENDED TAGS collapsible section
            let recs_badge = state.recommendations.len().to_string();
            if draw_minimizable_section_header(
                ui,
                "RECOMMENDED TAGS",
                Some(&recs_badge),
                *state.recs_expanded,
            ) {
                *state.recs_expanded = !*state.recs_expanded;
                outcome.layout_changed = true;
            }

            if *state.recs_expanded {
                egui::ScrollArea::vertical()
                    .id_salt((state.id_prefix, "right_recs_scroll"))
                    .min_scrolled_height(recs_h)
                    .max_height(recs_h)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        egui::Frame::none()
                            .inner_margin(egui::Margin::symmetric(10.0, 6.0))
                            .show(ui, |ui| {
                                if let Some(act) = show_recommended_tags_body(
                                    ui,
                                    state.selected_count,
                                    state.recommendations,
                                    state.tag_editor_ui,
                                ) {
                                    outcome.tag_action = Some(act);
                                }
                            });
                    });
            }

            // 4. ADD TO ALBUMS: one click adds the selected photo(s) to a pinned album.
            let albums_badge = state.pinned_albums.len().to_string();
            if draw_minimizable_section_header(
                ui,
                "ADD TO ALBUMS",
                Some(&albums_badge),
                albums_open,
            ) {
                ui.ctx().data_mut(|d| d.insert_persisted(albums_open_id, !albums_open));
            }
            if albums_open {
                egui::ScrollArea::vertical()
                    .id_salt((state.id_prefix, "right_albums_scroll"))
                    .max_height(albums_list_h)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        egui::Frame::none()
                            .inner_margin(egui::Margin::symmetric(10.0, 4.0))
                            .show(ui, |ui| {
                                if state.pinned_albums.is_empty() {
                                    ui.label(
                                        egui::RichText::new(
                                            "Right-click an album in the left sidebar and choose \"Show in Add to Albums panel\".",
                                        )
                                        .size(11.0)
                                        .color(palette::TEXT_MUTED),
                                    );
                                }
                                let can_add = state.selected_count > 0;
                                for album in state.pinned_albums {
                                    let resp = ui
                                        .add_enabled(
                                            can_add,
                                            egui::Button::new(format!("{}  ({})", album.name, album.count))
                                                .min_size(Vec2::new(ui.available_width(), 22.0)),
                                        )
                                        .on_hover_text(if can_add {
                                            "Add the selected photo(s) to this album"
                                        } else {
                                            "Select a photo first"
                                        });
                                    if resp.clicked() {
                                        outcome.add_to_album = Some(album.id.clone());
                                    }
                                }
                            });
                    });
            }
        });

    let new_w = panel_resp
        .response
        .rect
        .width()
        .clamp(RIGHT_PANEL_MIN_WIDTH, RIGHT_PANEL_MAX_WIDTH);
    if (new_w - *state.panel_width).abs() > 1.5 {
        *state.panel_width = new_w;
        outcome.layout_changed = true;
    }

    outcome
}

fn render_photo_info_body(
    ui: &mut Ui,
    selected_count: usize,
    selected_total_bytes: u64,
    single_info: Option<&SinglePhotoInfo<'_>>,
    caption_edit: &mut CaptionEditState,
    caption_commit: &mut Option<(String, String)>,
    reveal_photo: &mut Option<String>,
) {
    if let Some(info) = single_info {
        // Re-seed the buffer whenever a different photo (or an external change) is shown.
        if caption_edit.key != info.photo.key {
            caption_edit.key = info.photo.key.clone();
            caption_edit.text = info.caption.clone();
        }
        let editor_id = egui::Id::new(("caption_editor", &info.photo.key));
        let had_focus = ui.memory(|m| m.has_focus(editor_id));
        if !had_focus && caption_edit.text != info.caption {
            caption_edit.text = info.caption.clone();
        }
        ui.label(
            egui::RichText::new("Caption")
                .size(11.0)
                .color(palette::TEXT_MUTED),
        );
        let resp = ui.add(
            egui::TextEdit::multiline(&mut caption_edit.text)
                .id(editor_id)
                .desired_rows(2)
                .desired_width(f32::INFINITY)
                .hint_text("Add a caption…"),
        );
        if resp.lost_focus() && caption_edit.text.trim() != info.caption {
            *caption_commit = Some((info.photo.key.clone(), caption_edit.text.clone()));
        }
        ui.add_space(6.0);

        let location = match &info.photo.source {
            PhotoSource::Disk(p) => p
                .parent()
                .map(|par| par.display().to_string())
                .unwrap_or_default(),
        };

        egui::Grid::new("right_panel_photo_info_grid")
            .num_columns(2)
            .spacing([8.0, 5.0])
            .show(ui, |ui| {
                info_row(ui, "Filename", &info.photo.filename);
                info_row(ui, "Format", &info.photo.format_label);
                info_row(ui, "Dimensions", &info.dimensions_label);
                if let Some(tier) = &info.display_tier_label {
                    info_row(ui, "Display Tier", tier);
                }
                info_row(ui, "File Size", &info.photo.display_size());
                if let Some(dt) = &info.date_taken {
                    info_row(ui, "Date Taken", dt);
                }
                if let Some(cam) = &info.camera {
                    info_row(ui, "Camera", cam);
                }
                info_row(ui, "Modified", &info.photo.display_date());
                info_row(ui, "Folder", &info.photo.folder_name);
                if link_row(ui, "Location", &location, crate::platform::reveal_file_label()) {
                    *reveal_photo = Some(info.photo.key.clone());
                }
            });
    } else if selected_count > 1 {
        ui.label(
            egui::RichText::new(format!("{} photos selected", selected_count))
                .size(12.5)
                .strong()
                .color(palette::TEXT_PRIMARY),
        );
        ui.add_space(3.0);
        ui.label(
            egui::RichText::new(format!("Total size: {}", format_bytes(selected_total_bytes)))
                .size(11.5)
                .color(palette::TEXT_MUTED),
        );
        ui.add_space(2.0);
        ui.label(
            egui::RichText::new("Select a single photo to see individual file details and Date Taken.")
                .size(11.0)
                .color(palette::TEXT_MUTED),
        );
    } else {
        ui.label(
            egui::RichText::new("Select a photo to inspect its details and Date Taken.")
                .size(11.5)
                .color(palette::TEXT_MUTED),
        );
    }
}

/// An `info_row` whose value can be clicked. Returns true when it is.
fn link_row(ui: &mut Ui, label: &str, value: &str, hover: &str) -> bool {
    ui.label(
        egui::RichText::new(label)
            .size(11.5)
            .color(palette::TEXT_MUTED),
    );
    let clicked = ui
        .add(
            egui::Label::new(
                egui::RichText::new(value)
                    .size(11.5)
                    .underline()
                    .color(palette::ALIST_SELECTED),
            )
            .wrap()
            .sense(Sense::click()),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(hover)
        .clicked();
    ui.end_row();
    clicked
}

fn info_row(ui: &mut Ui, label: &str, value: &str) {
    ui.label(
        egui::RichText::new(label)
            .size(11.5)
            .color(palette::TEXT_MUTED),
    );
    ui.add(
        egui::Label::new(
            egui::RichText::new(value)
                .size(11.5)
                .color(palette::TEXT_PRIMARY),
        )
        .wrap(),
    );
    ui.end_row();
}
