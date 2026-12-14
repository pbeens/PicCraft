use crate::tags::{
    parse_tag_input, replace_active_tag_fragment, AutocompleteSuggestion, SelectionTagState,
    TagRecommendation,
};
use crate::theme::palette;
use egui::{Color32, Rounding, Stroke, Ui, Vec2};
use std::collections::HashSet;

#[derive(Debug, Default)]
pub struct TagEditorUiState {
    pub add_input: String,
    pub autocomplete_index: Option<usize>,
    pub renaming_tag_key: Option<String>,
    pub rename_input: String,
    pub dismissed_recommendations: HashSet<String>,
    /// Whether the Add tag drop-down was shown on the last frame.
    pub suggestions_open: bool,
    /// Applied tags scrolled out of sight above and below, as of the last frame.
    pub tags_out_of_sight: (usize, usize),
    /// Height all the applied tags need, as of the last frame.
    pub tags_height: f32,
    /// The selection whose Tags section was opened to fit all its tags, if any.
    pub opened_for: Option<String>,
    /// When the section was last opened or shrunk, in egui time.
    pub resized_at: Option<f64>,
}

#[derive(Debug, Clone)]
pub enum TagEditAction {
    AddTags(Vec<String>),
    RemoveTag(String),
    RenameTag { old_key: String, new_name: String },
    FilterByTag(String),
    DismissRecommendation(String),
    ResetDismissedRecommendations,
}

/// Packs chip indices into wrapped rows based on measured widths and available panel width.
fn wrap_chip_rows(widths: &[f32], max_row_width: f32, gap_x: f32) -> Vec<Vec<usize>> {
    let limit = max_row_width.max(80.0);
    let mut rows: Vec<Vec<usize>> = Vec::new();
    let mut cur_row: Vec<usize> = Vec::new();
    let mut cur_w = 0.0_f32;
    for (idx, &w) in widths.iter().enumerate() {
        if !cur_row.is_empty() && cur_w + gap_x + w > limit {
            rows.push(cur_row);
            cur_row = vec![idx];
            cur_w = w;
        } else {
            if !cur_row.is_empty() {
                cur_w += gap_x;
            }
            cur_row.push(idx);
            cur_w += w;
        }
    }
    if !cur_row.is_empty() {
        rows.push(cur_row);
    }
    rows
}

/// Renders the applied tags as wrapping chips. The boxes for adding and renaming tags are drawn
/// separately by `show_tag_inputs`, so they stay in sight however many tags there are.
pub fn show_tag_chips(
    ui: &mut Ui,
    selected_count: usize,
    selection_tags: &[SelectionTagState],
    state: &mut TagEditorUiState,
) -> Option<TagEditAction> {
    let mut action: Option<TagEditAction> = None;
    state.tags_out_of_sight = (0, 0);
    state.tags_height = 0.0;
    let top = ui.cursor().top();

    if selected_count == 0 {
        ui.label(
            egui::RichText::new(crate::platform::keys("Select one or more photos (Ctrl/Shift-click) to add or edit tags."))
                .size(11.5)
                .color(palette::TEXT_MUTED),
        );
        return None;
    }

    if selected_count > 1 {
        ui.horizontal(|ui| {
            egui::Frame::none()
                .fill(Color32::from_rgb(0xDF, 0xEC, 0xF5))
                .rounding(Rounding::same(3.0))
                .inner_margin(egui::Margin::symmetric(6.0, 1.5))
                .show(ui, |ui| {
                    ui.label(
                        egui::RichText::new(format!("{} photos selected", selected_count))
                            .size(11.0)
                            .strong()
                            .color(palette::ALIST_SELECTED),
                    );
                });
        });
        ui.label(
            egui::RichText::new(format!(
                "Changes apply to all {} selected photos.",
                selected_count
            ))
            .size(11.0)
            .color(palette::ALIST_SELECTED),
        );
        ui.add_space(3.0);
    }

    // 1. Existing applied tags (explicitly measured row wrapping so chips never overflow horizontally)
    if selection_tags.is_empty() {
        ui.label(
            egui::RichText::new("No tags yet.")
                .size(11.5)
                .color(palette::TEXT_MUTED),
        );
    } else {
        let gap_x = 5.0_f32;
        let max_row_w = (ui.available_width() - 2.0).max(80.0);
        let chip_labels: Vec<String> = selection_tags
            .iter()
            .map(|t| {
                if t.is_all() {
                    t.display_name.clone()
                } else {
                    format!("{} ({}/{})", t.display_name, t.applied_count, t.total_selected)
                }
            })
            .collect();
        let chip_widths: Vec<f32> = ui.fonts(|fonts| {
            let plus_all_w = fonts
                .layout_no_wrap(
                    "+All".to_string(),
                    egui::FontId::proportional(10.0),
                    Color32::WHITE,
                )
                .size()
                .x
                + 6.0;
            let x_w = fonts
                .layout_no_wrap(
                    "x".to_string(),
                    egui::FontId::proportional(10.5),
                    Color32::WHITE,
                )
                .size()
                .x
                + 6.0;
            selection_tags
                .iter()
                .enumerate()
                .map(|(i, t)| {
                    let lbl_w = fonts
                        .layout_no_wrap(
                            chip_labels[i].clone(),
                            egui::FontId::proportional(11.5),
                            Color32::WHITE,
                        )
                        .size()
                        .x;
                    // Frame padding (14) + stroke (2) + label + spacing + optional +All + x + safety cushion
                    let extra = if t.is_all() { 0.0 } else { plus_all_w + 3.0 };
                    lbl_w + extra + x_w + 22.0
                })
                .collect()
        });
        let rows = wrap_chip_rows(&chip_widths, max_row_w, gap_x);

        let mut row_spans: Vec<(egui::Rangef, usize)> = Vec::with_capacity(rows.len());
        for (row_idx, row) in rows.iter().enumerate() {
            if row_idx > 0 {
                ui.add_space(4.0);
            }
            let shown_row = ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap_x;
                for &idx in row {
                    let tag_state = &selection_tags[idx];
                    let is_all = tag_state.is_all();
                    let chip_bg = if is_all {
                        Color32::from_rgb(0xE1, 0xEE, 0xF7)
                    } else {
                        Color32::from_rgb(0xEB, 0xE8, 0xE1)
                    };
                    let chip_border = if is_all {
                        Color32::from_rgb(0x9E, 0xC2, 0xDA)
                    } else {
                        palette::BORDER_LIGHT
                    };

                    egui::Frame::none()
                        .fill(chip_bg)
                        .stroke(Stroke::new(1.0_f32, chip_border))
                        .rounding(Rounding::same(10.0))
                        .inner_margin(egui::Margin::symmetric(7.0, 2.5))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 3.0;
                                let lbl_resp = ui
                                    .add(
                                        egui::Label::new(
                                            egui::RichText::new(&chip_labels[idx])
                                                .size(11.5)
                                                .color(palette::TEXT_PRIMARY),
                                        )
                                        .sense(egui::Sense::click()),
                                    )
                                    .on_hover_text(
                                        "Click to filter library by this tag; double-click to rename",
                                    );
                                if lbl_resp.double_clicked() {
                                    state.renaming_tag_key = Some(tag_state.canonical_key.clone());
                                    state.rename_input = tag_state.display_name.clone();
                                } else if lbl_resp.clicked() {
                                    action = Some(TagEditAction::FilterByTag(
                                        tag_state.canonical_key.clone(),
                                    ));
                                }

                                if !is_all {
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                egui::RichText::new("+All")
                                                    .size(10.0)
                                                    .color(palette::ALIST_SELECTED),
                                            )
                                            .frame(false),
                                        )
                                        .on_hover_text(format!(
                                            "Apply \"{}\" to all {} selected photos",
                                            tag_state.display_name, selected_count
                                        ))
                                        .clicked()
                                    {
                                        action = Some(TagEditAction::AddTags(vec![
                                            tag_state.display_name.clone(),
                                        ]));
                                    }
                                }

                                if ui
                                    .add(
                                        egui::Button::new(
                                            egui::RichText::new("x")
                                                .size(10.5)
                                                .color(palette::TEXT_MUTED),
                                        )
                                        .frame(false),
                                    )
                                    .on_hover_text(if selected_count > 1 {
                                        format!(
                                            "Remove \"{}\" from all {} selected photos",
                                            tag_state.display_name, selected_count
                                        )
                                    } else {
                                        format!("Remove \"{}\"", tag_state.display_name)
                                    })
                                    .clicked()
                                {
                                    action = Some(TagEditAction::RemoveTag(
                                        tag_state.canonical_key.clone(),
                                    ));
                                }
                            });
                        });
                }
            });
            row_spans.push((shown_row.response.rect.y_range(), row.len()));
        }
        state.tags_height = row_spans.last().map_or(0.0, |(r, _)| r.max - top);
        state.tags_out_of_sight = count_out_of_sight(&row_spans, ui.clip_rect().y_range());
    }

    ui.add_space(6.0);
    ui.label(
        egui::RichText::new(
            "Tag edits are saved in per-folder .piccraft.json; original image files are never modified.",
        )
        .size(10.0)
        .color(palette::TEXT_MUTED),
    );

    action
}

/// Height of the line that says how many tags are out of sight.
pub const MORE_TAGS_HEIGHT: f32 = 20.0;

/// Counts the tags above and below `view`, given each row's position and number of tags.
/// A row counts as out of sight when more than half of it is.
fn count_out_of_sight(rows: &[(egui::Rangef, usize)], view: egui::Rangef) -> (usize, usize) {
    let sum = |hidden: &dyn Fn(f32) -> bool| -> usize {
        rows.iter().filter(|(r, _)| hidden(r.center())).map(|(_, n)| n).sum()
    };
    (sum(&|y| y < view.min), sum(&|y| y > view.max))
}

/// What was clicked on the line under a tag list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoreTagsClick {
    Above,
    Below,
    ShowLess,
}

/// Draws the line under a tag list that doesn't fit, such as "15 above" and "22 more below", with
/// "Show less" between them while the section is `opened` to fit its tags. The line has its own
/// space, so clicking it too often never lands on a tag.
pub fn show_more_tags_line(
    ui: &mut Ui,
    (above, below): (usize, usize),
    opened: bool,
) -> Option<MoreTagsClick> {
    let (line, _) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), MORE_TAGS_HEIGHT),
        egui::Sense::hover(),
    );
    ui.painter().hline(line.x_range(), line.top(), Stroke::new(1.0_f32, palette::BORDER_LIGHT));
    // Where the parts meet, as fractions of the width.
    let (less_from, below_from) = if opened { (0.32, 0.66) } else { (0.5, 0.5) };
    let parts = [
        (
            MoreTagsClick::Above,
            (0.0, less_from),
            (above > 0).then(|| format!("{above} above")),
            "Scroll up to more tags",
        ),
        (
            MoreTagsClick::ShowLess,
            (less_from, below_from),
            opened.then(|| "Show less".to_string()),
            "Return the sections to their usual sizes",
        ),
        (
            MoreTagsClick::Below,
            (below_from, 1.0),
            (below > 0).then(|| {
                if opened { format!("{below} below") } else { format!("{below} more below") }
            }),
            if opened { "Scroll down to more tags" } else { "Make room to show all the tags" },
        ),
    ];
    let mut clicked = None;
    for (what, (from, to), label, hint) in parts {
        let Some(label) = label else {
            continue;
        };
        let part = egui::Rect::from_x_y_ranges(
            egui::Rangef::new(
                egui::lerp(line.x_range(), from),
                egui::lerp(line.x_range(), to),
            ),
            line.y_range(),
        );
        let resp = ui
            .interact(part, ui.id().with(("more_tags", hint)), egui::Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(hint);
        let painter = ui.painter();
        if resp.hovered() {
            painter.rect_filled(part, Rounding::ZERO, palette::ALIST_HOVER_SOFT);
        }
        let text = painter.layout_no_wrap(
            label,
            egui::FontId::proportional(11.0),
            palette::ALIST_SELECTED,
        );
        let width = text.size().x + 12.0;
        let x = match what {
            MoreTagsClick::Above => part.left() + 10.0,
            MoreTagsClick::ShowLess => part.center().x - width / 2.0,
            MoreTagsClick::Below => part.right() - 10.0 - width,
        };
        let arrow = egui::pos2(x + 4.0, part.center().y);
        let tip = if what == MoreTagsClick::Below { 3.0 } else { -3.0 };
        painter.add(egui::Shape::convex_polygon(
            vec![
                arrow + Vec2::new(-4.0, -tip),
                arrow + Vec2::new(4.0, -tip),
                arrow + Vec2::new(0.0, tip),
            ],
            palette::ALIST_SELECTED,
            Stroke::NONE,
        ));
        let text_pos = egui::pos2(x + 12.0, part.center().y - text.size().y / 2.0);
        painter.galley(text_pos, text, palette::ALIST_SELECTED);
        if resp.clicked() {
            clicked = Some(what);
        }
    }
    clicked
}

/// Width left for a text box that shares its row with buttons of these labels. Guessing too much
/// would push the row, and with it the whole Inspector, wider.
fn text_box_width(ui: &Ui, button_labels: &[&str], font: egui::FontId) -> f32 {
    const TEXT_BOX_MARGIN: f32 = 8.0;
    let spacing = ui.spacing();
    let gap = spacing.item_spacing.x + spacing.button_padding.x * 2.0;
    let buttons: f32 = button_labels
        .iter()
        .map(|l| {
            let text = ui.fonts(|f| f.layout_no_wrap(l.to_string(), font.clone(), Color32::WHITE));
            text.size().x + gap
        })
        .sum();
    (ui.available_width() - buttons - TEXT_BOX_MARGIN - 2.0).max(60.0)
}

/// Renders the rename box (while a tag is being renamed) and the Add tag box, whose suggestions
/// open as a drop-down over the rest of the panel.
pub fn show_tag_inputs(
    ui: &mut Ui,
    id_prefix: &str,
    selected_count: usize,
    autocomplete_suggestions: &[AutocompleteSuggestion],
    state: &mut TagEditorUiState,
) -> Option<TagEditAction> {
    let mut action: Option<TagEditAction> = None;

    // Optional inline Rename editor (Enter to commit, Escape to cancel)
    if let Some(old_key) = state.renaming_tag_key.clone() {
        egui::Frame::none()
            .fill(Color32::from_rgb(0xFA, 0xF8, 0xF3))
            .stroke(Stroke::new(1.0_f32, palette::BORDER_LIGHT))
            .rounding(Rounding::same(4.0))
            .inner_margin(egui::Margin::symmetric(6.0, 5.0))
            .show(ui, |ui| {
                ui.label(
                    egui::RichText::new("Rename tag across library:")
                        .size(11.0)
                        .color(palette::TEXT_MUTED),
                );
                ui.horizontal(|ui| {
                    let font = egui::TextStyle::Button.resolve(ui.style());
                    let box_w = text_box_width(ui, &["Save", "Cancel"], font);
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut state.rename_input)
                            .id(egui::Id::new((id_prefix, "rename_tag_input")))
                            .desired_width(box_w),
                    );
                    let enter = resp.lost_focus()
                        && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    let esc = (resp.has_focus() || resp.lost_focus())
                        && ui.input(|i| i.key_pressed(egui::Key::Escape));

                    if enter || ui.small_button("Save").clicked() {
                        let new_name = state.rename_input.trim().to_string();
                        if !new_name.is_empty() {
                            action = Some(TagEditAction::RenameTag { old_key, new_name });
                        }
                        state.renaming_tag_key = None;
                        state.rename_input.clear();
                    } else if esc || ui.small_button("Cancel").clicked() {
                        state.renaming_tag_key = None;
                        state.rename_input.clear();
                    }
                });
            });
        ui.add_space(4.0);
    }

    // Inline Add Tag input with live auto-completion (Tab completes, Up/Down selects, Enter commits, Escape cancels)
    let input_id = egui::Id::new((id_prefix, "add_tag_input"));
    let input_had_focus = ui.memory(|m| m.focused() == Some(input_id));

    if autocomplete_suggestions.is_empty() {
        state.autocomplete_index = None;
    } else if let Some(idx) = state.autocomplete_index {
        if idx >= autocomplete_suggestions.len() {
            state.autocomplete_index = Some(autocomplete_suggestions.len() - 1);
        }
    }

    // Intercept ArrowDown / ArrowUp / Tab before TextEdit processes them so keyboard
    // navigation through autocomplete never loses focus or moves away from the field.
    let mut tab_completed = false;
    if input_had_focus && !autocomplete_suggestions.is_empty() {
        let len = autocomplete_suggestions.len();
        if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown)) {
            state.autocomplete_index = Some(match state.autocomplete_index {
                None => 0,
                Some(i) => (i + 1) % len,
            });
        } else if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp)) {
            state.autocomplete_index = Some(match state.autocomplete_index {
                None => len - 1,
                Some(0) => len - 1,
                Some(i) => i - 1,
            });
        } else if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Tab)) {
            let pick = state.autocomplete_index.unwrap_or(0).min(len - 1);
            let chosen = &autocomplete_suggestions[pick].display_name;
            state.add_input = replace_active_tag_fragment(&state.add_input, chosen);
            state.autocomplete_index = None;
            tab_completed = true;
        }
    }

    let mut request_refocus = tab_completed;
    let prev_input = state.add_input.clone();

    let input_row = ui.horizontal(|ui| {
        let btn_lbl = if selected_count > 1 {
            format!("+ Add ({})", selected_count)
        } else {
            "+ Add".to_string()
        };
        let input_w = text_box_width(ui, &[&btn_lbl], egui::FontId::proportional(11.5));
        let resp = ui.add(
            egui::TextEdit::singleline(&mut state.add_input)
                .id(input_id)
                .hint_text("Add tag (Enter)...")
                .desired_width(input_w),
        );

        if state.add_input != prev_input && !tab_completed {
            state.autocomplete_index = None;
        }

        let pressed_enter =
            resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let pressed_escape = (resp.has_focus() || resp.lost_focus())
            && ui.input(|i| i.key_pressed(egui::Key::Escape));

        if pressed_escape {
            state.add_input.clear();
            state.autocomplete_index = None;
            resp.surrender_focus();
        } else {
            let commit_clicked = ui
                .add_enabled(
                    !state.add_input.trim().is_empty(),
                    egui::Button::new(
                        egui::RichText::new(btn_lbl)
                            .size(11.5)
                            .color(Color32::WHITE),
                    )
                    .fill(palette::ALIST_SELECTED)
                    .rounding(Rounding::same(3.0)),
                )
                .clicked();

            if pressed_enter || commit_clicked {
                let effective_text = if pressed_enter {
                    if let Some(idx) = state.autocomplete_index {
                        if let Some(sug) = autocomplete_suggestions.get(idx) {
                            replace_active_tag_fragment(&state.add_input, &sug.display_name)
                        } else {
                            state.add_input.clone()
                        }
                    } else {
                        state.add_input.clone()
                    }
                } else {
                    state.add_input.clone()
                };
                let parsed = parse_tag_input(&effective_text);
                if !parsed.is_empty() {
                    action = Some(TagEditAction::AddTags(parsed));
                    state.add_input.clear();
                    state.autocomplete_index = None;
                    if pressed_enter {
                        request_refocus = true;
                    }
                }
            }
        }
    });

    // Live auto-completion drop-down, below the Add Tag input or above it near the window's edge.
    // It stays while the mouse is over it, because clicking a suggestion takes the focus away.
    let popup_id = egui::Id::new((id_prefix, "add_tag_suggestions"));
    let row = input_row.response.rect;
    let over_popup = state.suggestions_open
        && ui
            .memory(|m| m.area_rect(popup_id))
            .zip(ui.input(|i| i.pointer.latest_pos()))
            .is_some_and(|(rect, pos)| rect.contains(pos));
    state.suggestions_open = !autocomplete_suggestions.is_empty()
        && !state.add_input.trim().is_empty()
        && (ui.memory(|m| m.has_focus(input_id)) || over_popup);
    if state.suggestions_open {
        let height = autocomplete_suggestions.len() as f32 * 23.0 + 10.0;
        let area = egui::Area::new(popup_id)
            .order(egui::Order::Foreground)
            .constrain(true);
        let area = if row.bottom() + height > ui.ctx().screen_rect().bottom() {
            area.pivot(egui::Align2::LEFT_BOTTOM)
                .fixed_pos(row.left_top() - Vec2::new(0.0, 3.0))
        } else {
            area.fixed_pos(row.left_bottom() + Vec2::new(0.0, 3.0))
        };
        area.show(ui.ctx(), |ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        egui::Frame::none()
            .fill(Color32::WHITE)
            .stroke(Stroke::new(1.0_f32, palette::BORDER_LIGHT))
            .rounding(Rounding::same(4.0))
            .shadow(ui.style().visuals.popup_shadow)
            .inner_margin(egui::Margin::symmetric(4.0, 3.0))
            .show(ui, |ui| {
                ui.set_width(row.width() - 10.0);
                for (i, sug) in autocomplete_suggestions.iter().enumerate() {
                    let is_highlighted = state.autocomplete_index == Some(i);
                    let row_w = ui.available_width();
                    let (rect, resp) =
                        ui.allocate_exact_size(Vec2::new(row_w, 21.0), egui::Sense::click());
                    let hovered = resp.hovered();
                    if is_highlighted || hovered {
                        ui.painter().rect_filled(
                            rect,
                            Rounding::same(3.0),
                            if is_highlighted {
                                palette::ALIST_SELECTED
                            } else {
                                palette::ALIST_HOVER_SOFT
                            },
                        );
                    }

                    let text_col = if is_highlighted {
                        Color32::WHITE
                    } else {
                        palette::TEXT_PRIMARY
                    };
                    let muted_col = if is_highlighted {
                        Color32::from_rgb(0xD8, 0xE8, 0xF2)
                    } else {
                        palette::TEXT_MUTED
                    };

                    ui.painter().text(
                        egui::Pos2::new(rect.left() + 6.0, rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        &sug.display_name,
                        egui::FontId::proportional(11.5),
                        text_col,
                    );

                    let right_meta = if (state.autocomplete_index.is_none() && i == 0) || is_highlighted {
                        if sug.photo_count > 0 {
                            format!("({})  Tab", sug.photo_count)
                        } else {
                            "saved  Tab".to_string()
                        }
                    } else if sug.photo_count > 0 {
                        format!("({})", sug.photo_count)
                    } else {
                        "saved".to_string()
                    };
                    ui.painter().text(
                        egui::Pos2::new(rect.right() - 6.0, rect.center().y),
                        egui::Align2::RIGHT_CENTER,
                        right_meta,
                        egui::FontId::proportional(10.5),
                        muted_col,
                    );

                    if resp
                        .on_hover_text(format!(
                            "Click to apply \"{}\" (or press Tab to complete)",
                            sug.display_name
                        ))
                        .clicked()
                    {
                        let completed =
                            replace_active_tag_fragment(&state.add_input, &sug.display_name);
                        let parsed = parse_tag_input(&completed);
                        if !parsed.is_empty() {
                            action = Some(TagEditAction::AddTags(parsed));
                            state.add_input.clear();
                            state.autocomplete_index = None;
                            request_refocus = true;
                        }
                    }
                }
            });
        });
    }

    if request_refocus {
        ui.memory_mut(|m| m.request_focus(input_id));
    }

    action
}

/// Renders compact, priority-ordered wrapping Recommended Tag chips inside their own
/// collapsible right-panel section.
pub fn show_recommended_tags_body(
    ui: &mut Ui,
    selected_count: usize,
    recommendations: &[TagRecommendation],
    state: &mut TagEditorUiState,
) -> Option<TagEditAction> {
    let mut action: Option<TagEditAction> = None;

    if selected_count == 0 {
        ui.label(
            egui::RichText::new("Select a photo to see related tag suggestions.")
                .size(11.0)
                .color(palette::TEXT_MUTED),
        );
        return None;
    }

    if !state.dismissed_recommendations.is_empty() {
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add(
                        egui::Button::new(
                            egui::RichText::new(format!(
                                "Show {} hidden",
                                state.dismissed_recommendations.len()
                            ))
                            .size(10.5)
                            .color(palette::ALIST_SELECTED),
                        )
                        .frame(false),
                    )
                    .clicked()
                {
                    action = Some(TagEditAction::ResetDismissedRecommendations);
                }
            });
        });
        ui.add_space(2.0);
    }

    if recommendations.is_empty() {
        ui.label(
            egui::RichText::new(
                "No suggestions yet. Tag a few photos together to build local tag recommendations.",
            )
            .size(11.0)
            .color(palette::TEXT_MUTED),
        );
    } else {
        let gap_x = 5.0_f32;
        let max_row_w = (ui.available_width() - 2.0).max(80.0);
        let rec_labels: Vec<String> = recommendations
            .iter()
            .map(|r| format!("+ {}", r.tag))
            .collect();
        let rec_widths: Vec<f32> = ui.fonts(|fonts| {
            let x_w = fonts
                .layout_no_wrap(
                    "x".to_string(),
                    egui::FontId::proportional(10.5),
                    Color32::WHITE,
                )
                .size()
                .x
                + 6.0;
            rec_labels
                .iter()
                .map(|lbl| {
                    let lbl_w = fonts
                        .layout_no_wrap(
                            lbl.clone(),
                            egui::FontId::proportional(11.5),
                            Color32::WHITE,
                        )
                        .size()
                        .x;
                    lbl_w + x_w + 22.0
                })
                .collect()
        });
        let rows = wrap_chip_rows(&rec_widths, max_row_w, gap_x);

        for (row_idx, row) in rows.iter().enumerate() {
            if row_idx > 0 {
                ui.add_space(4.0);
            }
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap_x;
                for &idx in row {
                    let rec = &recommendations[idx];
                    egui::Frame::none()
                        .fill(Color32::from_rgb(0xEE, 0xF5, 0xFA))
                        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(0xB8, 0xD2, 0xE6)))
                        .rounding(Rounding::same(10.0))
                        .inner_margin(egui::Margin::symmetric(7.0, 2.5))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                if ui
                                    .add(
                                        egui::Button::new(
                                            egui::RichText::new(&rec_labels[idx])
                                                .size(11.5)
                                                .color(palette::ALIST_SELECTED),
                                        )
                                        .frame(false),
                                    )
                                    .on_hover_text(if selected_count > 1 {
                                        format!(
                                            "Add \"{}\" to all {} selected photos",
                                            rec.tag, selected_count
                                        )
                                    } else {
                                        format!("Add \"{}\"", rec.tag)
                                    })
                                    .clicked()
                                {
                                    action = Some(TagEditAction::AddTags(vec![rec.tag.clone()]));
                                }

                                if ui
                                    .add(
                                        egui::Button::new(
                                            egui::RichText::new("x")
                                                .size(10.5)
                                                .color(palette::TEXT_MUTED),
                                        )
                                        .frame(false),
                                    )
                                    .on_hover_text("Hide this recommendation")
                                    .clicked()
                                {
                                    action = Some(TagEditAction::DismissRecommendation(
                                        rec.canonical_key.clone(),
                                    ));
                                }
                            });
                        });
                }
            });
        }
    }

    action
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::Rangef;

    #[test]
    fn counts_tags_scrolled_out_of_sight() {
        let rows: Vec<(Rangef, usize)> =
            (0..10).map(|i| (Rangef::new(i as f32 * 30.0, i as f32 * 30.0 + 25.0), 3)).collect();
        assert_eq!(count_out_of_sight(&rows, Rangef::new(0.0, 300.0)), (0, 0));
        // Rows 0 to 2 fit, and less than half of row 3 shows.
        assert_eq!(count_out_of_sight(&rows, Rangef::new(0.0, 100.0)), (0, 21));
        assert_eq!(count_out_of_sight(&rows, Rangef::new(200.0, 300.0)), (21, 0));
    }
}
