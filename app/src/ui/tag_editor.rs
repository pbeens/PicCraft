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

/// Renders the unified Tags editor (with wrapping tag chips and live auto-completion)
/// and compact, priority-ordered Recommended Tags.
#[allow(clippy::too_many_arguments)]
pub fn show_tag_editor_section(
    ui: &mut Ui,
    id_prefix: &str,
    selected_count: usize,
    selection_tags: &[SelectionTagState],
    autocomplete_suggestions: &[AutocompleteSuggestion],
    recommendations: &[TagRecommendation],
    state: &mut TagEditorUiState,
) -> Option<TagEditAction> {
    let mut action: Option<TagEditAction> = None;

    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new("Tags")
                .size(13.0)
                .strong()
                .color(palette::ALAYOUT_TITLE_TEXT),
        );
        if selected_count > 1 {
            egui::Frame::none()
                .fill(Color32::from_rgb(0xDF, 0xEC, 0xF5))
                .rounding(Rounding::same(3.0))
                .inner_margin(egui::Margin::symmetric(6.0, 1.5))
                .show(ui, |ui| {
                    ui.label(
                        egui::RichText::new(format!("{} photos", selected_count))
                            .size(11.0)
                            .strong()
                            .color(palette::ALIST_SELECTED),
                    );
                });
        }
    });

    if selected_count == 0 {
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new("Select one or more photos (Ctrl/Shift-click) to add or edit tags.")
                .size(11.5)
                .color(palette::TEXT_MUTED),
        );
        return None;
    }

    if selected_count > 1 {
        ui.label(
            egui::RichText::new(format!(
                "Changes below will apply to all {} selected photos.",
                selected_count
            ))
            .size(11.0)
            .color(palette::ALIST_SELECTED),
        );
    }

    ui.add_space(4.0);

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

        for (row_idx, row) in rows.iter().enumerate() {
            if row_idx > 0 {
                ui.add_space(4.0);
            }
            ui.horizontal(|ui| {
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
        }
    }

    // Optional inline Rename editor (Enter to commit, Escape to cancel)
    if let Some(old_key) = state.renaming_tag_key.clone() {
        ui.add_space(4.0);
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
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut state.rename_input)
                            .id(egui::Id::new((id_prefix, "rename_tag_input")))
                            .desired_width((ui.available_width() - 88.0).max(90.0)),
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
    }

    // 2. Inline Add Tag input with live auto-completion (Tab completes, Up/Down selects, Enter commits, Escape cancels)
    ui.add_space(6.0);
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

    ui.horizontal(|ui| {
        let btn_lbl = if selected_count > 1 {
            format!("+ Add ({})", selected_count)
        } else {
            "+ Add".to_string()
        };
        let input_w = (ui.available_width() - 78.0).max(100.0);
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

    // Live auto-completion dropdown directly below the Add Tag input
    if !autocomplete_suggestions.is_empty() && !state.add_input.trim().is_empty() {
        ui.add_space(2.0);
        egui::Frame::none()
            .fill(Color32::WHITE)
            .stroke(Stroke::new(1.0_f32, palette::BORDER_LIGHT))
            .rounding(Rounding::same(4.0))
            .inner_margin(egui::Margin::symmetric(4.0, 3.0))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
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
    }

    if request_refocus {
        ui.memory_mut(|m| m.request_focus(input_id));
    }

    // 3. Recommended Tags section (compact priority-ordered wrapping chips, no repetitive subtitle text)
    ui.add_space(10.0);
    ui.separator();
    ui.add_space(2.0);
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new("Recommended Tags")
                .size(12.5)
                .strong()
                .color(palette::ALAYOUT_TITLE_TEXT),
        );
        if !state.dismissed_recommendations.is_empty() {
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
        }
    });
    ui.add_space(4.0);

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
