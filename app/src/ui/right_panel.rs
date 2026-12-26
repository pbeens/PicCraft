use crate::model::{format_bytes, PhotoItem, PhotoSource};
use crate::tags::{AutocompleteSuggestion, SelectionTagState, TagRecommendation};
use crate::theme::palette;
use crate::ui::tag_editor::{
    show_more_tags_line, show_recommended_tags_body, show_tag_chips, show_tag_inputs,
    MORE_TAGS_HEIGHT, MoreTagsClick, TagEditAction, TagEditorUiState,
};
use crate::ui::tree_panel::{ask_to_fit, take_fit, draw_minimizable_section_header, draw_vertical_splitter};
use egui::{Color32, Pos2, Rounding, Sense, Stroke, Ui, Vec2};

pub const RIGHT_PANEL_MIN_WIDTH: f32 = 220.0;
/// The panel can always be this wide, and up to half the window when that is wider.
pub const RIGHT_PANEL_MAX_WIDTH: f32 = 420.0;
const DOCKED_RAIL_WIDTH: f32 = 24.0;

pub struct SinglePhotoInfo<'a> {
    /// The photo, or the JPEG of a pair, which its caption, alt text and tags are kept under.
    pub photo: &'a PhotoItem,
    /// The file described: `photo`, or its RAW while the Photo Viewer shows that.
    pub file: &'a PhotoItem,
    /// The file's name. In the library, a RAW/JPEG pair adds the RAW's type.
    pub name: String,
    pub dimensions_label: String,
    pub date_taken: Option<String>,
    /// Camera make and model from EXIF, when the file has them.
    pub camera: Option<String>,
    /// Lens, exposure, focal length, flash and GPS position, once read.
    pub details: Option<crate::photo_details::PhotoDetails>,
    /// Where the GPS position opens when clicked.
    pub map_service: crate::model::MapService,
    pub display_tier_label: Option<String>,
    /// Hide the filesystem location in privacy-safe screenshot demos.
    pub hide_location: bool,
    /// Stored caption for the photo (empty when none).
    pub caption: String,
    /// Stored alt text for the photo (empty when none).
    pub alt_text: String,
}

/// Text buffer for the caption editor; `key` is the photo the buffer belongs to.
#[derive(Debug, Default)]
pub struct CaptionEditState {
    pub key: String,
    pub text: String,
}

/// Text buffer for the alt text box; `key` is the photo the buffer belongs to.
#[derive(Debug, Default)]
pub struct AltTextEditState {
    pub key: String,
    pub text: String,
    /// Typed but not saved yet.
    pub dirty: bool,
    /// Photo open in the separate alt text window, which takes over from the box meanwhile.
    pub window_key: Option<String>,
}

impl AltTextEditState {
    /// Takes the unsaved text, if any, as `(photo key, text)`.
    pub fn take_unsaved(&mut self) -> Option<(String, String)> {
        std::mem::take(&mut self.dirty).then(|| (self.key.clone(), self.text.clone()))
    }
}

/// Keeps how tall a section's contents are, and draws again if that changed.
fn remember_content(ui: &Ui, id: egui::Id, height: f32) {
    if ui.ctx().data(|d| d.get_temp::<f32>(id)).is_none_or(|h| (h - height).abs() > 0.5) {
        ui.ctx().data_mut(|d| d.insert_temp(id, height));
        ui.ctx().request_repaint();
    }
}

/// Dragging a divider while the Tags section is opened carries on from the sizes on screen.
fn keep_opened_sizes(state: &mut RightPanelState<'_>, opened: bool, info_h: f32, recs_h: f32) {
    if opened && state.tag_editor_ui.opened_for.take().is_some() {
        if *state.info_expanded {
            *state.info_height = info_h;
        }
        if *state.recs_expanded {
            *state.recs_height = recs_h;
        }
    }
}

/// Finds room for a Tags section that needs `needed` height: first from Recommended Tags, then from
/// Photo Info. A leftover too small to be useful goes to the tags as well.
fn make_room_for_tags(needed: f32, info_h: f32, tags_h: f32, recs_h: f32) -> (f32, f32, f32) {
    const SMALLEST_USEFUL: f32 = 30.0;
    let mut missing = (needed - tags_h).max(0.0);
    let mut take = |h: f32| {
        let left = (h - missing).max(0.0);
        let left = if left < h && left < SMALLEST_USEFUL { 0.0 } else { left };
        missing = (missing - (h - left)).max(0.0);
        left
    };
    let recs = take(recs_h);
    let info = take(info_h);
    (info, tags_h + (info_h - info) + (recs_h - recs), recs)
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
    pub alt_text_edit: &'a mut AltTextEditState,
    /// Pinned albums (newest first) for the one-click "Add to Albums" section.
    pub pinned_albums: &'a [crate::albums::AlbumSummary],
    pub map: &'a mut crate::ui::map_pane::MapPane,
    /// Maps may be loaded.
    pub map_on: bool,
}

#[derive(Debug, Default)]
pub struct RightPanelOutcome {
    pub tag_action: Option<TagEditAction>,
    /// `(photo key, new caption)` when the user finished editing a caption.
    pub caption_commit: Option<(String, String)>,
    /// `(photo key, new alt text)` when the user finished editing it.
    pub alt_text_commit: Option<(String, String)>,
    /// `(photo key, current text)` when the user asked for the larger alt text window.
    pub open_alt_text_window: Option<(String, String)>,
    pub layout_changed: bool,
    /// Photo key whose Location was clicked, to show it in the system file manager.
    pub reveal_photo: Option<String>,
    /// Map address to open in the browser, when the GPS position was clicked.
    pub open_map: Option<String>,
    /// The person agreed to load maps.
    pub turn_on_map: bool,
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

    let max_width = (ctx.screen_rect().width() * 0.5).max(RIGHT_PANEL_MAX_WIDTH);
    let clamped_w = state.panel_width.clamp(RIGHT_PANEL_MIN_WIDTH, max_width);

    let panel_resp = egui::SidePanel::right("right_inspector_panel")
        .resizable(true)
        .default_width(clamped_w)
        .width_range(RIGHT_PANEL_MIN_WIDTH..=max_width)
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
            const MIN_TAGS_H: f32 = 96.0;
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
            let avail_h = ui.available_height();
            let map_open_id = egui::Id::new((state.id_prefix, "right_map_open"));
            let mut map_open: bool = ui.ctx().data_mut(|d| *d.get_persisted_mut_or(map_open_id, true));
            // Closed without a position. Until the photo has been read, it stays as it was for the last one.
            let gps = state.single_info.as_ref().and_then(|i| i.details.as_ref()).map(|d| d.gps.is_some());
            let gps_id = egui::Id::new((state.id_prefix, "right_map_gps"));
            if let Some(gps) = gps { ui.ctx().data_mut(|d| d.insert_temp(gps_id, gps)); }
            let map_wanted = map_open;
            map_open &= gps.or_else(|| ui.ctx().data(|d| d.get_temp(gps_id))).unwrap_or(false);
            let map_h = (avail_h * 0.22).clamp(110.0, 200.0);
            let map_chrome = 23.0 + if map_open { map_h + 2.0 } else { 0.0 };
            let chrome_h = 3.0 * 23.0 + 2.0 * 8.0 + 14.0 + albums_chrome + map_chrome;

            // CAPTION & ALT TEXT is as tall as its text, as measured in the last frame, and scrolls
            // when the other open sections would be left without room.
            let words_open_id = egui::Id::new((state.id_prefix, "right_words_open"));
            let words_open: bool = ui.ctx().data_mut(|d| *d.get_persisted_mut_or(words_open_id, true));
            let words_height_id = egui::Id::new((state.id_prefix, "right_words_height"));
            let words_h = if words_open {
                let wanted: f32 = ui.ctx().data(|d| d.get_temp(words_height_id)).unwrap_or(140.0);
                let others = [(info_open, MIN_INFO_H), (tags_open, MIN_TAGS_H), (recs_open, MIN_RECS_H)]
                    .iter().filter(|(open, _)| *open).map(|(_, h)| h).sum::<f32>();
                wanted.min((avail_h - chrome_h - 23.0 - others).max(MIN_INFO_H))
            } else {
                0.0
            };
            let chrome_h = chrome_h + 23.0 + words_h;
            let distributable = (avail_h - chrome_h).max(60.0);

            // How tall their contents were when last drawn. With Tags closed nothing else fills the
            // Inspector, so neither is made taller than that.
            let info_content_id = egui::Id::new((state.id_prefix, "right_info_content"));
            let recs_content_id = egui::Id::new((state.id_prefix, "right_recs_content"));
            let content = |id| ui.ctx().data(|d| d.get_temp::<f32>(id)).unwrap_or(f32::INFINITY);
            let info_all = content(info_content_id).max(MIN_INFO_H);
            let recs_all = content(recs_content_id).max(MIN_RECS_H);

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
                        let i = if info_all + recs_all <= distributable { info_all } else { state.info_height.clamp(MIN_INFO_H, max_i).min(info_all) };
                        let r = (distributable - i).max(MIN_RECS_H).min(recs_all);
                        (i, 0.0, r, max_i, (distributable - MIN_INFO_H).max(MIN_RECS_H))
                    }
                    (false, true, true) => {
                        let max_r = (distributable - MIN_TAGS_H).max(MIN_RECS_H);
                        let r = state.recs_height.clamp(MIN_RECS_H, max_r);
                        let t = (distributable - r).max(MIN_TAGS_H);
                        (0.0, t, r, MIN_INFO_H, max_r)
                    }
                    (true, false, false) => {
                        let i = distributable.max(MIN_INFO_H).min(info_all);
                        (i, 0.0, 0.0, i, MIN_RECS_H)
                    }
                    (false, true, false) => (0.0, distributable.max(MIN_TAGS_H), 0.0, MIN_INFO_H, MIN_RECS_H),
                    (false, false, true) => {
                        let r = distributable.max(MIN_RECS_H).min(recs_all);
                        (0.0, 0.0, r, MIN_INFO_H, r)
                    }
                    (false, false, false) => (0.0, 0.0, 0.0, MIN_INFO_H, MIN_RECS_H),
                };

            // The Add tag box stays at the bottom of the Tags section and only the tags scroll. Its
            // height changes while a tag is being renamed, so last frame's height is used.
            const LIST_MARGIN: f32 = 6.0;
            let inputs_id = egui::Id::new((state.id_prefix, "right_tags_inputs_height"));
            let inputs_h = if state.selected_count == 0 {
                0.0
            } else {
                ui.ctx().data(|d| d.get_temp(inputs_id)).unwrap_or(34.0)
            };
            let more_line_h = MORE_TAGS_HEIGHT + ui.spacing().item_spacing.y;

            // "n more below" opens the Tags section to fit all the tags of this selection.
            let selection = match &state.single_info {
                Some(info) => info.photo.key.clone(),
                None => format!("{} photos", state.selected_count),
            };
            let tags_need =
                state.tag_editor_ui.tags_height + LIST_MARGIN + 4.0 + inputs_h + more_line_h;
            let opened = tags_open
                && state.tag_editor_ui.opened_for.as_ref() == Some(&selection)
                && tags_need > tags_h + more_line_h;
            if !opened {
                state.tag_editor_ui.opened_for = None;
            }
            let (info_h, tags_h, recs_h) = if opened {
                make_room_for_tags(tags_need, info_h, tags_h, recs_h)
            } else {
                (info_h, tags_h, recs_h)
            };

            // Showing every tag is worth more than the map for the moment.
            let map_hidden = opened && map_open && tags_h < tags_need;
            let tags_h = if map_hidden { tags_h + map_h + 2.0 } else { tags_h };
            map_open &= !map_hidden;
            // And then more than the caption and alt text.
            let words_hidden = opened && words_open && tags_h < tags_need;
            let tags_h = if words_hidden { tags_h + words_h } else { tags_h };
            let words_shown = words_open && !words_hidden;

            // CAPTION & ALT TEXT collapsible section
            if draw_minimizable_section_header(ui, "CAPTION & ALT TEXT", None, words_shown) {
                if words_hidden { state.tag_editor_ui.opened_for = None; }
                else { ui.ctx().data_mut(|d| d.insert_persisted(words_open_id, !words_open)); }
            }
            if words_shown {
                let drawn = egui::ScrollArea::vertical()
                    .id_salt((state.id_prefix, "right_words_scroll"))
                    .min_scrolled_height(words_h)
                    .max_height(words_h)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        egui::Frame::none()
                            .inner_margin(egui::Margin::symmetric(10.0, 6.0))
                            .show(ui, |ui| words_body(ui, state.single_info.as_ref(), state.caption_edit, state.alt_text_edit, &mut outcome));
                    });
                remember_content(ui, words_height_id, drawn.content_size.y);
            } else if let Some(typed) = state.alt_text_edit.take_unsaved() {
                outcome.alt_text_commit = Some(typed);
            }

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
                *state.info_expanded && info_h > 0.0,
            ) {
                if opened && *state.info_expanded && info_h == 0.0 {
                    // It only looks minimized because the tags took its place: bring it back.
                    state.tag_editor_ui.opened_for = None;
                } else {
                    *state.info_expanded = !*state.info_expanded;
                    if *state.info_expanded {
                        state.tag_editor_ui.opened_for = None;
                        ask_to_fit(ui, "right_info");
                    }
                }
                outcome.layout_changed = true;
            }

            if *state.info_expanded && info_h > 0.0 {
                let drawn = egui::ScrollArea::vertical()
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
                                    &mut outcome,
                                );
                            });
                    });
                remember_content(ui, info_content_id, drawn.content_size.y);
                if take_fit(ui, "right_info") {
                    *state.info_height = drawn.content_size.y;
                    outcome.layout_changed = true;
                }
            }

            // Draggable vertical splitter between PHOTO INFO and TAGS
            let (info_drag_y, info_drag_stopped) = draw_vertical_splitter(
                ui,
                "right_info_splitter",
                "Drag up or down to resize Photo Info",
            );
            if info_drag_y.abs() > 0.0 {
                keep_opened_sizes(state, opened, info_h, recs_h);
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
                if *state.tags_expanded { ask_to_fit(ui, "right_tags"); }
                outcome.layout_changed = true;
            }

            if *state.tags_expanded {
                let list_h = tags_h - inputs_h;
                // When the tags don't fit, a line under them says how many are out of sight.
                let show_more_line = opened
                    || (state.selected_count > 0
                        && state.tag_editor_ui.tags_height + LIST_MARGIN > list_h);
                let more_line_h = if show_more_line { more_line_h } else { 0.0 };
                let chips_h = (list_h - more_line_h).max(24.0);
                let mut list = egui::ScrollArea::vertical()
                    .id_salt((state.id_prefix, "right_tags_scroll"))
                    .min_scrolled_height(chips_h)
                    .max_height(chips_h)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        egui::Frame::none()
                            .inner_margin(egui::Margin::symmetric(10.0, 6.0))
                            .show(ui, |ui| {
                                if let Some(act) = show_tag_chips(
                                    ui,
                                    state.selected_count,
                                    state.selection_tags,
                                    state.tag_editor_ui,
                                ) {
                                    outcome.tag_action = Some(act);
                                }
                            });
                    });
                if show_more_line {
                    let view_h = list.inner_rect.height();
                    let out_of_sight = state.tag_editor_ui.tags_out_of_sight;
                    let scroll = match show_more_tags_line(ui, out_of_sight, opened) {
                        Some(MoreTagsClick::Below) if !opened && info_h + recs_h > 0.0 => {
                            state.tag_editor_ui.opened_for = Some(selection.clone());
                            state.tag_editor_ui.resized_at = Some(ui.input(|i| i.time));
                            list.state.offset.y = 0.0;
                            list.state.store(ui.ctx(), list.id);
                            ui.ctx().request_repaint();
                            0.0
                        }
                        Some(MoreTagsClick::ShowLess) => {
                            state.tag_editor_ui.opened_for = None;
                            state.tag_editor_ui.resized_at = Some(ui.input(|i| i.time));
                            ui.ctx().request_repaint();
                            0.0
                        }
                        Some(MoreTagsClick::Below) => 1.0,
                        Some(MoreTagsClick::Above) => -1.0,
                        None => 0.0,
                    };
                    if scroll != 0.0 {
                        let step = (view_h - 30.0).max(20.0) * scroll;
                        let end = (list.content_size.y - view_h).max(0.0);
                        list.state.offset.y = (list.state.offset.y + step).clamp(0.0, end);
                        list.state.store(ui.ctx(), list.id);
                        ui.ctx().request_repaint();
                    }
                }
                if state.selected_count > 0 {
                    let top = ui.cursor().top();
                    let inputs = egui::Frame::none()
                        .inner_margin(egui::Margin { left: 10.0, right: 10.0, top: 5.0, bottom: 4.0 })
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            show_tag_inputs(
                                ui,
                                state.id_prefix,
                                state.selected_count,
                                state.autocomplete_suggestions,
                                state.tag_editor_ui,
                            )
                        });
                    if inputs.inner.is_some() {
                        outcome.tag_action = inputs.inner;
                    }
                    let height = ui.cursor().top() - top + ui.spacing().item_spacing.y;
                    ui.ctx().data_mut(|d| d.insert_temp(inputs_id, height));
                    if (height - inputs_h).abs() > 0.5 {
                        ui.ctx().request_repaint();
                    }
                }
            }

            // Just opened: like "n more below", it takes the room it needs for this photo.
            if tags_open && take_fit(ui, "right_tags") {
                state.tag_editor_ui.opened_for = Some(selection.clone());
                state.tag_editor_ui.resized_at = Some(ui.input(|i| i.time));
            }

            // Draggable vertical splitter between TAGS and RECOMMENDED TAGS
            let (recs_drag_y, recs_drag_stopped) = draw_vertical_splitter(
                ui,
                "right_recs_splitter",
                "Drag up or down to resize Recommended Tags",
            );
            if recs_drag_y.abs() > 0.0 {
                keep_opened_sizes(state, opened, info_h, recs_h);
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
                *state.recs_expanded && recs_h > 0.0,
            ) {
                if opened && *state.recs_expanded && recs_h == 0.0 {
                    state.tag_editor_ui.opened_for = None;
                } else {
                    *state.recs_expanded = !*state.recs_expanded;
                    if *state.recs_expanded {
                        state.tag_editor_ui.opened_for = None;
                        ask_to_fit(ui, "right_recs");
                    }
                }
                outcome.layout_changed = true;
            }

            if *state.recs_expanded && recs_h > 0.0 {
                let drawn = egui::ScrollArea::vertical()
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
                remember_content(ui, recs_content_id, drawn.content_size.y);
                if take_fit(ui, "right_recs") {
                    *state.recs_height = drawn.content_size.y;
                    outcome.layout_changed = true;
                }
            }

            // 4. MAP: where the photo was taken.
            let map_top = ui.cursor().min;
            let map_title = if gps == Some(false) { crate::ui::map_pane::NO_GPS_TITLE } else { "MAP" };
            let map_clicked = draw_minimizable_section_header(ui, map_title, None, map_open);
            if let Some(gps) = gps { crate::ui::map_pane::gps_mark(ui, map_top, map_title, gps); }
            if map_clicked && gps != Some(false) {
                if map_hidden { state.tag_editor_ui.opened_for = None; }
                else { ui.ctx().data_mut(|d| d.insert_persisted(map_open_id, !map_wanted)); }
            }
            if map_open {
                let info = state.single_info.as_ref();
                let at = info.and_then(|i| i.details.as_ref()?.gps);
                let key = info.map_or("", |i| i.photo.key.as_str());
                let map = state.map.show_small(ui, map_h, key, at, state.map_on);
                outcome.turn_on_map |= map.turn_on;
                if map.open_url.is_some() { outcome.open_map = map.open_url; }
            }

            // 5. ADD TO ALBUMS: one click adds the selected photo(s) to a pinned album.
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

    // Opening or shrinking the Tags section moves everything under the mouse. Ignore the second click
    // of a double-click, which could otherwise filter by a tag or add one.
    let now = ctx.input(|i| i.time);
    if state.tag_editor_ui.resized_at.is_some_and(|t| now - t < 0.5)
        && ctx.input(|i| i.pointer.any_released())
    {
        outcome.tag_action = None;
        outcome.add_to_album = None;
        state.tag_editor_ui.renaming_tag_key = None;
    }

    let new_w = panel_resp
        .response
        .rect
        .width()
        .clamp(RIGHT_PANEL_MIN_WIDTH, max_width);
    if (new_w - *state.panel_width).abs() > 1.5 {
        *state.panel_width = new_w;
        outcome.layout_changed = true;
    }

    outcome
}

/// Tallest the alt text box gets before it scrolls, about five lines.
const ALT_TEXT_MAX_H: f32 = 84.0;

/// Alt text box: grows with the text up to `ALT_TEXT_MAX_H`, then scrolls.
fn alt_text_box(
    ui: &mut Ui,
    photo_key: &str,
    stored: &str,
    edit: &mut AltTextEditState,
    outcome: &mut RightPanelOutcome,
) {
    if edit.key != photo_key {
        // Another photo was chosen mid-edit: keep what was typed for the previous one.
        outcome.alt_text_commit = edit.take_unsaved();
        edit.key = photo_key.to_string();
        edit.text = stored.to_string();
    } else if !edit.dirty && edit.text != stored {
        edit.text = stored.to_string();
    }
    let in_window = edit.window_key.as_deref() == Some(photo_key);
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new("Alt text")
                .size(11.0)
                .color(palette::TEXT_MUTED),
        )
        .on_hover_text("Describes the picture for people who can't see it, for example on a website.");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .add_enabled(!in_window, egui::Button::new("Pop Out").small())
                .on_hover_text("Edit in a larger window")
                .clicked()
            {
                outcome.open_alt_text_window = Some((photo_key.to_string(), edit.text.clone()));
                edit.dirty = false;
            }
        });
    });
    egui::ScrollArea::vertical()
        .id_salt(("alt_text_scroll", photo_key))
        .max_height(ALT_TEXT_MAX_H)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            let resp = ui.add_enabled(
                !in_window,
                egui::TextEdit::multiline(&mut edit.text)
                    .id(egui::Id::new(("alt_text_editor", photo_key)))
                    .desired_rows(2)
                    .desired_width(f32::INFINITY)
                    .hint_text("Describe the picture…"),
            );
            if resp.changed() {
                edit.dirty = true;
            }
            if resp.lost_focus() && edit.dirty {
                outcome.alt_text_commit = edit.take_unsaved();
            }
        });
}

/// The caption and alt text of the one photo selected.
fn words_body(
    ui: &mut Ui,
    single_info: Option<&SinglePhotoInfo<'_>>,
    caption_edit: &mut CaptionEditState,
    alt_text_edit: &mut AltTextEditState,
    outcome: &mut RightPanelOutcome,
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
            outcome.caption_commit = Some((info.photo.key.clone(), caption_edit.text.clone()));
        }
        ui.add_space(4.0);
        alt_text_box(ui, &info.photo.key, &info.alt_text, alt_text_edit, outcome);
    } else {
        ui.label(egui::RichText::new("Select one photo to write its caption and alt text.").size(11.0).color(palette::TEXT_MUTED));
    }
}

fn render_photo_info_body(
    ui: &mut Ui,
    selected_count: usize,
    selected_total_bytes: u64,
    single_info: Option<&SinglePhotoInfo<'_>>,
    outcome: &mut RightPanelOutcome,
) {
    if let Some(info) = single_info {
        let location = match &info.file.source {
            PhotoSource::Disk(p) => p
                .parent()
                .map(|par| par.display().to_string())
                .unwrap_or_default(),
        };

        egui::Grid::new("right_panel_photo_info_grid")
            .num_columns(2)
            .spacing([8.0, 5.0])
            .show(ui, |ui| {
                info_row(ui, "Filename", &info.name);
                info_row(ui, "Format", &info.file.format_label);
                info_row(ui, "Dimensions", &info.dimensions_label);
                if let Some(tier) = &info.display_tier_label {
                    info_row(ui, "Display Tier", tier);
                }
                info_row(ui, "File Size", &info.file.display_size());
                if let Some(dt) = &info.date_taken {
                    info_row(ui, "Date Taken", dt);
                }
                if let Some(cam) = &info.camera {
                    info_row(ui, "Camera", cam);
                }
                if let Some(details) = &info.details {
                    if let Some(lens) = &details.lens {
                        info_row(ui, "Lens", lens);
                    }
                    if let Some(exposure) = &details.exposure {
                        info_row(ui, "Exposure", exposure);
                    }
                    if let Some(focal) = &details.focal_length {
                        info_row(ui, "Focal Length", focal);
                    }
                    if let Some(flash) = &details.flash {
                        info_row(ui, "Flash", flash);
                    }
                    if let Some(gps) = &details.gps {
                        let hover = format!("Show on {}", info.map_service.label());
                        if link_row(ui, "GPS", &gps.label(), &hover) {
                            outcome.open_map = Some(gps.map_url(info.map_service));
                        }
                    }
                }
                info_row(ui, "Modified", &info.file.display_date());
                info_row(ui, "Folder", &info.file.folder_name);
                if !info.hide_location {
                    if link_row(ui, "Location", &location, crate::platform::reveal_file_label()) {
                        outcome.reveal_photo = Some(info.file.key.clone());
                    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Modifiers, PointerButton, RawInput, Rect};

    const SCREEN: Vec2 = Vec2::new(1600.0, 900.0);

    /// Draws the Inspector beside a long scrolling grid, plus a left sidebar with its own scroll
    /// list, and drives them with a simulated mouse.
    struct Harness {
        ctx: egui::Context,
        width: f32,
        photo: PhotoItem,
        time: f64,
        tags: Vec<SelectionTagState>,
        selected_count: usize,
        suggestions: Vec<AutocompleteSuggestion>,
        tag_ui: TagEditorUiState,
        tag_action: Option<TagEditAction>,
    }

    impl Harness {
        fn new(width: f32) -> Self {
            let ctx = egui::Context::default();
            crate::theme::apply_piccraft_style(&ctx);
            let folder = r"D:\Pictures\2012\201207 Trip Out West Day 14 Alice's Restaurant";
            let mut h = Self {
                ctx,
                width,
                photo: PhotoItem {
                    key: "photo".into(),
                    source: PhotoSource::Disk(format!(r"{folder}\a.jpg").into()),
                    filename: "S100_1467_20120714_a_long_file_name_from_the_camera.jpg".into(),
                    folder_key: folder.into(),
                    folder_name: "201207 Trip Out West Day 14 Alice's Restaurant".into(),
                    file_size: 1,
                    modified_secs: 0,
                    format_label: "JPG".into(),
                    dimensions: None,
                },
                time: 0.0,
                tags: Vec::new(),
                selected_count: 1,
                suggestions: Vec::new(),
                tag_ui: TagEditorUiState::default(),
                tag_action: None,
            };
            for _ in 0..5 {
                h.frame(vec![]);
            }
            h
        }

        fn frame(&mut self, events: Vec<Event>) {
            self.time += 1.0 / 60.0;
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SCREEN)),
                time: Some(self.time),
                events,
                ..Default::default()
            };
            let ctx = self.ctx.clone();
            let _ = ctx.run(input, |ctx| {
                let rows = |ui: &mut Ui| {
                    egui::ScrollArea::vertical()
                        .drag_to_scroll(false) // as in the library grid
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.allocate_space(Vec2::new(50.0, 9000.0));
                        });
                };
                egui::SidePanel::left("test_sidebar")
                    .resizable(true)
                    .default_width(250.0)
                    .frame(egui::Frame::none())
                    .show(ctx, rows);
                let mut state = RightPanelState {
                    id_prefix: "test",
                    panel_open: &mut true,
                    panel_width: &mut self.width,
                    info_expanded: &mut true,
                    tags_expanded: &mut true,
                    recs_expanded: &mut true,
                    info_height: &mut 180.0,
                    recs_height: &mut 120.0,
                    selected_count: self.selected_count,
                    selected_total_bytes: 1,
                    single_info: Some(SinglePhotoInfo {
                        photo: &self.photo,
                        file: &self.photo,
                        name: self.photo.filename.clone(),
                        dimensions_label: "1600 × 1200 px".into(),
                        date_taken: None,
                        camera: None,
                        details: None,
                        map_service: crate::model::MapService::default(),
                        display_tier_label: None,
                        hide_location: false,
                        caption: String::new(),
                        alt_text: String::new(),
                    }),
                    selection_tags: &self.tags,
                    autocomplete_suggestions: &self.suggestions,
                    recommendations: &[],
                    tag_editor_ui: &mut self.tag_ui,
                    caption_edit: &mut CaptionEditState::default(),
                    alt_text_edit: &mut AltTextEditState::default(),
                    pinned_albums: &[],
                    map: &mut crate::ui::map_pane::MapPane::new(None),
                    map_on: false,
                };
                let out = show_right_panel(ctx, &mut state);
                if out.tag_action.is_some() {
                    self.tag_action = out.tag_action;
                }
                egui::CentralPanel::default()
                    .frame(egui::Frame::none())
                    .show(ctx, rows);
            });
        }

        fn line_hovered(&self, panel: &str) -> bool {
            self.ctx
                .read_response(egui::Id::new(panel).with("__resize"))
                .is_some_and(|r| r.hovered())
        }

        fn press(&mut self, pos: Pos2, pressed: bool) {
            self.frame(vec![Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            }]);
        }

        /// Clicks the line between the tags and the Add tag box.
        fn click_under_tags(&mut self, x: f32) {
            let add = self.ctx.read_response(egui::Id::new(("test", "add_tag_input"))).unwrap().rect;
            let pos = Pos2::new(x, add.top() - 17.0);
            for _ in 0..3 {
                self.frame(vec![Event::PointerMoved(pos)]);
            }
            self.press(pos, true);
            self.press(pos, false);
            for _ in 0..40 {
                self.frame(vec![]);
            }
        }

        fn drag(&mut self, from_x: f32, to_x: f32) {
            let y = 400.0;
            for _ in 0..7 {
                self.frame(vec![Event::PointerMoved(Pos2::new(from_x, y))]);
            }
            self.press(Pos2::new(from_x, y), true);
            for step in 1..=20 {
                let x = from_x + (to_x - from_x) * step as f32 / 20.0;
                self.frame(vec![Event::PointerMoved(Pos2::new(x, y))]);
            }
            // A moment at the end, while the details table rewraps to the new width.
            for _ in 0..10 {
                self.frame(vec![]);
            }
            self.press(Pos2::new(to_x, y), false);
            self.frame(vec![]);
        }
    }

    /// Draws only the alt text box, as if `key` were selected. Returns its height and the outcome.
    fn alt_text_frame(
        ctx: &egui::Context,
        key: &str,
        stored: &str,
        edit: &mut AltTextEditState,
        events: Vec<Event>,
    ) -> (f32, RightPanelOutcome) {
        let mut outcome = RightPanelOutcome::default();
        let mut height = 0.0;
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, Vec2::new(300.0, 800.0))),
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                height = ui
                    .scope(|ui| alt_text_box(ui, key, stored, edit, &mut outcome))
                    .response
                    .rect
                    .height();
            });
        });
        (height, outcome)
    }

    #[test]
    fn long_alt_text_scrolls_instead_of_filling_the_inspector() {
        let ctx = egui::Context::default();
        let long = "A red barn beside a frozen lake at dawn. ".repeat(100);
        let (mut short_h, mut long_h) = (0.0, 0.0);
        for _ in 0..3 {
            short_h = alt_text_frame(&ctx, "a", "A barn.", &mut Default::default(), vec![]).0;
            long_h = alt_text_frame(&ctx, "b", &long, &mut Default::default(), vec![]).0;
        }
        assert!(long_h > short_h + 20.0, "grows with the text: {short_h} {long_h}");
        assert!(long_h < ALT_TEXT_MAX_H + 40.0, "then scrolls: {long_h}");
    }

    #[test]
    fn typed_alt_text_is_kept_when_another_photo_is_chosen() {
        let ctx = egui::Context::default();
        let mut edit = AltTextEditState::default();
        alt_text_frame(&ctx, "a", "", &mut edit, vec![]);
        ctx.memory_mut(|m| m.request_focus(egui::Id::new(("alt_text_editor", "a"))));
        let (_, out) = alt_text_frame(&ctx, "a", "", &mut edit, vec![Event::Text("A barn".into())]);
        assert!(edit.dirty && out.alt_text_commit.is_none(), "still typing");

        let (_, out) = alt_text_frame(&ctx, "b", "A lake", &mut edit, vec![]);
        assert_eq!(out.alt_text_commit, Some(("a".to_string(), "A barn".to_string())));
        assert_eq!((edit.key.as_str(), edit.text.as_str(), edit.dirty), ("b", "A lake", false));
    }

    #[test]
    fn add_tag_box_stays_in_sight_with_many_tags_and_suggestions_can_be_clicked() {
        let input = egui::Id::new(("test", "add_tag_input"));
        let mut h = Harness::new(300.0);
        let few = h.ctx.read_response(input).unwrap().rect;
        h.tags = (0..200)
            .map(|i| SelectionTagState {
                canonical_key: format!("tag {i}"),
                display_name: format!("Tag {i}"),
                applied_count: 1,
                total_selected: 1,
            })
            .collect();
        for _ in 0..5 {
            h.frame(vec![]);
        }
        let many = h.ctx.read_response(input).unwrap();
        assert_eq!(many.rect, few, "the box doesn't move");
        assert!(many.interact_rect.height() > 15.0, "and isn't cut off: {:?}", many.interact_rect);

        // It says how many are out of sight. Clicking that opens the section as far as it can go,
        // and after that it scrolls.
        let (above, below) = h.tag_ui.tags_out_of_sight;
        assert!(above == 0 && (100..200).contains(&below), "{above} {below}");
        h.click_under_tags(SCREEN.x - 40.0);
        let opened = h.tag_ui.tags_out_of_sight;
        assert!(opened.0 == 0 && opened.1 < below - 20, "{opened:?}, was {below}");
        let mut clicks = 0;
        while h.tag_ui.tags_out_of_sight.1 > 0 {
            h.click_under_tags(SCREEN.x - 40.0);
            clicks += 1;
            assert!(clicks < 100, "{:?}", h.tag_ui.tags_out_of_sight);
        }
        assert!(clicks > 1 && h.tag_ui.tags_out_of_sight.0 > 50);
        // Clicking once more at the end does nothing, rather than hitting a tag.
        h.click_under_tags(SCREEN.x - 40.0);
        assert!(h.tag_action.is_none());

        h.click_under_tags(SCREEN.x - 150.0); // Show less
        assert!(h.tag_ui.opened_for.is_none());
        assert_eq!(h.ctx.read_response(input).unwrap().rect, few);

        // Renaming keeps both boxes in sight.
        h.tag_ui.renaming_tag_key = Some("tag 1".into());
        for _ in 0..40 {
            h.frame(vec![]);
        }
        let rename = h.ctx.read_response(egui::Id::new(("test", "rename_tag_input"))).unwrap().rect;
        let add = h.ctx.read_response(input).unwrap().rect;
        assert!(rename.bottom() < add.top() && (add.top() - few.top()).abs() < 1.0);
        assert!((h.width - 300.0).abs() < 1.0, "the Inspector got wider: {}", h.width);
        h.tag_ui.renaming_tag_key = None;

        // Nor does a big selection, with its longer button, push the Inspector wider.
        h.selected_count = 12_345;
        for _ in 0..40 {
            h.frame(vec![]);
        }
        assert!((h.width - 300.0).abs() < 1.0, "the Inspector got wider: {}", h.width);
        h.selected_count = 1;
        for _ in 0..3 {
            h.frame(vec![]);
        }

        // Suggestions drop down below the box, and clicking one adds it.
        h.suggestions = vec![AutocompleteSuggestion {
            display_name: "Barn".into(),
            canonical_key: "barn".into(),
            photo_count: 3,
        }];
        h.ctx.memory_mut(|m| m.request_focus(input));
        h.frame(vec![Event::Text("Ba".into())]);
        for _ in 0..3 {
            h.frame(vec![]);
        }
        let popup = h
            .ctx
            .memory(|m| m.area_rect(egui::Id::new(("test", "add_tag_suggestions"))))
            .expect("suggestions are shown");
        assert!(popup.top() >= few.bottom() && popup.height() > 20.0, "{popup:?}");
        let pos = popup.center();
        for _ in 0..3 {
            h.frame(vec![Event::PointerMoved(pos)]);
        }
        h.press(pos, true);
        h.frame(vec![]);
        h.press(pos, false);
        h.frame(vec![]);
        assert!(
            matches!(&h.tag_action, Some(TagEditAction::AddTags(t)) if t == &vec!["Barn".to_string()]),
            "{:?}",
            h.tag_action
        );
    }

    #[test]
    fn caption_and_alt_text_close_apart_from_photo_info() {
        let input = egui::Id::new(("test", "add_tag_input"));
        let mut h = Harness::new(300.0);
        let caption = egui::Id::new(("caption_editor", &h.photo.key));
        let open = h.ctx.read_response(caption).expect("the caption box").rect;
        let tags = h.ctx.read_response(input).unwrap().rect;
        // The header is just above the "Caption" label.
        let header = Pos2::new(open.left() + 40.0, open.top() - 32.0);
        h.press(header, true);
        h.press(header, false);
        for _ in 0..3 { h.frame(vec![]); }
        assert!(h.ctx.read_response(caption).is_none(), "closed");
        let now = h.ctx.read_response(input).unwrap().rect;
        assert!(now.bottom() <= SCREEN.y && (now.bottom() - tags.bottom()).abs() < 4.0, "the tags get the room: {tags:?} {now:?}");
        h.press(header, true);
        h.press(header, false);
        for _ in 0..3 { h.frame(vec![]); }
        assert_eq!(h.ctx.read_response(caption).unwrap().rect, open);
    }

    #[test]
    fn opening_the_tags_section_fits_them_all_for_that_photo_only() {
        let input = egui::Id::new(("test", "add_tag_input"));
        let mut h = Harness::new(300.0);
        let usual = h.ctx.read_response(input).unwrap().rect;
        h.tags = (0..60)
            .map(|i| SelectionTagState {
                canonical_key: format!("tag {i}"),
                display_name: format!("Tag {i}"),
                applied_count: 1,
                total_selected: 1,
            })
            .collect();
        for _ in 0..5 {
            h.frame(vec![]);
        }
        assert!(h.tag_ui.tags_out_of_sight.1 > 0);
        h.click_under_tags(SCREEN.x - 40.0);
        assert_eq!(h.tag_ui.tags_out_of_sight, (0, 0));
        assert!(h.ctx.read_response(input).unwrap().rect.bottom() < SCREEN.y - 60.0);

        h.photo.key = "another photo".into();
        for _ in 0..5 {
            h.frame(vec![]);
        }
        assert_eq!(h.ctx.read_response(input).unwrap().rect, usual);
    }

    #[test]
    fn room_for_tags_comes_from_recommendations_first() {
        assert_eq!(make_room_for_tags(150.0, 180.0, 200.0, 120.0), (180.0, 200.0, 120.0));
        assert_eq!(make_room_for_tags(250.0, 180.0, 200.0, 120.0), (180.0, 250.0, 70.0));
        // 10 px of recommendations would be no use, so the tags get them.
        assert_eq!(make_room_for_tags(310.0, 180.0, 200.0, 120.0), (180.0, 320.0, 0.0));
        assert_eq!(make_room_for_tags(400.0, 180.0, 200.0, 120.0), (100.0, 400.0, 0.0));
        assert_eq!(make_room_for_tags(900.0, 180.0, 200.0, 120.0), (0.0, 500.0, 0.0));
    }

    /// The thin scroll bar beside a panel's resize line used to swap the mouse with the line on
    /// every frame, so the scroll bar flashed and the line was hard to grab.
    #[test]
    fn scroll_bars_do_not_flicker_beside_panel_resize_lines() {
        let mut problems = Vec::new();
        for (panel, line_x) in [
            ("right_inspector_panel", SCREEN.x - 300.0),
            ("test_sidebar", 250.0),
        ] {
            for half_px in -18_i32..=18 {
                let offset = half_px as f32 * 0.5;
                let mut h = Harness::new(300.0);
                h.frame(vec![Event::PointerMoved(Pos2::new(line_x + offset, 400.0))]);
                for _ in 0..40 {
                    h.frame(vec![]);
                }
                let first = h.line_hovered(panel);
                let steady = (0..20).all(|_| {
                    h.frame(vec![]);
                    h.line_hovered(panel) == first
                });
                if !steady {
                    problems.push(format!("{panel} flickers at {offset} px"));
                } else if offset.abs() <= 4.0 && !first {
                    problems.push(format!("{panel} can't be grabbed at {offset} px"));
                }
            }
        }
        assert!(problems.is_empty(), "{problems:#?}");
    }

    #[test]
    fn inspector_can_be_dragged_wider_and_narrower() {
        for grab in [-3.0, 0.0, 3.0] {
            let mut h = Harness::new(420.0);
            let line = SCREEN.x - 420.0;
            h.drag(line + grab, line - 200.0);
            assert!((h.width - 620.0).abs() < 8.0, "wider: {}", h.width);
            let line = SCREEN.x - h.width;
            h.drag(line + grab, SCREEN.x - 260.0);
            assert!((h.width - 260.0).abs() < 8.0, "narrower: {}", h.width);
            // It always leaves at least half the window for photos.
            let line = SCREEN.x - h.width;
            h.drag(line + grab, 300.0);
            assert!((h.width - SCREEN.x * 0.5).abs() < 8.0, "widest: {}", h.width);
        }
    }
}
