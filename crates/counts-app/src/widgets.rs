use crate::theme::Palette;
use counts_core::{Commodity, Party, format_code_name, matches_query, rank_match};
use eframe::egui::{self, Color32, CornerRadius, Popup, PopupCloseBehavior, RichText, Stroke};
use uuid::Uuid;

/// Searchable Party Picker dropdown.
/// Searches across short-form `code`, full `name`, and computed word initials (e.g. `"FM"` / `"rkp"`).
/// Ranked so exact code > code prefix > initials > name prefix > substring.
/// Returns `true` if `selected` changed.
#[allow(clippy::too_many_arguments)]
pub fn searchable_party_picker(
    ui: &mut egui::Ui,
    id_salt: &str,
    selected: &mut Option<Uuid>,
    parties: &[Party],
    allow_none: bool,
    none_label: &str,
    width: f32,
    p: Palette,
) -> bool {
    let mut changed = false;
    let base_id = ui.make_persistent_id(id_salt);
    let query_id = base_id.with("query");
    let popup_id = base_id.with("popup");
    let focus_id = base_id.with("search_input");
    let was_open_id = base_id.with("was_open");

    let active_parties: Vec<&Party> = parties.iter().filter(|pt| pt.is_active).collect();
    let current_label = selected
        .and_then(|id| parties.iter().find(|pt| pt.id == id))
        .map(|pt| format_code_name(pt.code.as_deref(), &pt.name))
        .unwrap_or_else(|| none_label.to_string());

    let btn_label = truncate_chars(&current_label, ((width / 7.5) as usize).max(16));
    let btn_resp = ui
        .add_sized(
            [width, 26.0],
            egui::Button::new(
                egui::text::LayoutJob::simple_singleline(
                    format!("{btn_label}  ▾"),
                    egui::TextStyle::Body.resolve(ui.style()),
                    p.text_primary,
                ),
            )
            .fill(p.bg_card)
            .stroke(Stroke::new(1.0, p.border))
            .corner_radius(CornerRadius::same(6)),
        )
        .on_hover_text("Click to search by name, short code, or initials");

    let mut is_open = Popup::is_id_open(ui.ctx(), popup_id);
    if btn_resp.clicked() {
        is_open = !is_open;
    }
    let was_open: bool = ui.data_mut(|d| d.get_temp(was_open_id).unwrap_or(false));
    let just_opened = is_open && !was_open;
    ui.data_mut(|d| d.insert_temp(was_open_id, is_open));

    let mut query: String = ui.data_mut(|d| d.get_temp(query_id).unwrap_or_default());
    if just_opened {
        query.clear();
    }

    let popup_w = width.max(290.0);
    let mut should_close = false;

    Popup::from_toggle_button_response(&btn_resp)
        .id(popup_id)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .width(popup_w)
        .show(|ui| {
            ui.set_min_width(popup_w - 8.0);
            let search_resp = ui.add(
                egui::TextEdit::singleline(&mut query)
                    .id(focus_id)
                    .hint_text("Type short code, initials, or name...")
                    .desired_width(popup_w - 16.0),
            );
            if just_opened {
                search_resp.request_focus();
            }

            let mut filtered: Vec<(&Party, u8)> = active_parties
                .iter()
                .copied()
                .filter(|pt| matches_query(&query, &pt.name, pt.code.as_deref()))
                .map(|pt| (pt, rank_match(&query, &pt.name, pt.code.as_deref())))
                .collect();
            filtered.sort_by(|a, b| {
                a.1.cmp(&b.1)
                    .then_with(|| a.0.name.to_lowercase().cmp(&b.0.name.to_lowercase()))
            });

            // Enter selects the top-ranked match immediately for fast keyboard entry
            if search_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                if let Some((top, _)) = filtered.first() {
                    if *selected != Some(top.id) {
                        *selected = Some(top.id);
                        changed = true;
                    }
                    should_close = true;
                } else if allow_none && query.trim().is_empty() {
                    if selected.is_some() {
                        *selected = None;
                        changed = true;
                    }
                    should_close = true;
                }
            }

            ui.add_space(4.0);
            ui.separator();

            egui::ScrollArea::vertical()
                .max_height(240.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    if allow_none && query.trim().is_empty() {
                        let is_sel = selected.is_none();
                        if picker_row_button(ui, is_sel, None, none_label, None, p) {
                            if selected.is_some() {
                                *selected = None;
                                changed = true;
                            }
                            should_close = true;
                        }
                    }

                    if filtered.is_empty() {
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new("No matching parties.")
                                .size(12.0)
                                .color(p.text_muted),
                        );
                    } else {
                        for (pt, _) in filtered.into_iter().take(60) {
                            let is_sel = *selected == Some(pt.id);
                            let cat = pt.party_type.label();
                            if picker_row_button(
                                ui,
                                is_sel,
                                pt.code.as_deref(),
                                &pt.name,
                                Some(cat),
                                p,
                            ) {
                                if *selected != Some(pt.id) {
                                    *selected = Some(pt.id);
                                    changed = true;
                                }
                                should_close = true;
                            }
                        }
                    }
                });
        });

    if should_close {
        Popup::close_id(ui.ctx(), popup_id);
        query.clear();
        ui.data_mut(|d| d.insert_temp(was_open_id, false));
    }
    ui.data_mut(|d| d.insert_temp(query_id, query));

    changed
}

/// Inline searchable Fruit / Commodity input with a quick short-code dropdown picker.
/// Supports typing custom fruit names directly OR picking from catalog by `code`, `name`, or initials.
/// If `rate_text` is provided and blank (or `"0"` / `"0.00"`), picking a fruit prefills its `default_rate`.
/// Returns `true` if the commodity text changed via selection or typing.
pub fn searchable_fruit_picker(
    ui: &mut egui::Ui,
    id_salt: &str,
    commodity_text: &mut String,
    rate_text: Option<&mut String>,
    commodities: &[Commodity],
    width: f32,
    p: Palette,
) -> bool {
    let mut changed = false;
    let base_id = ui.make_persistent_id(id_salt);
    let popup_id = base_id.with("popup");

    let active: Vec<&Commodity> = commodities.iter().filter(|c| c.is_active).collect();

    let btn_w = 24.0;
    let text_w = (width - btn_w - 4.0).max(80.0);

    let mut te_resp_opt = None;
    let mut btn_resp_opt = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let te = ui.add_sized(
            [text_w, 26.0],
            egui::TextEdit::singleline(commodity_text).hint_text("Fruit / code..."),
        );
        if te.changed() {
            changed = true;
            Popup::open_id(ui.ctx(), popup_id);
        }
        if te.gained_focus() {
            Popup::open_id(ui.ctx(), popup_id);
        }
        let btn = ui
            .add_sized(
                [btn_w, 26.0],
                egui::Button::new(RichText::new("▾").size(12.0).color(p.text_primary))
                    .fill(p.bg_card)
                    .stroke(Stroke::new(1.0, p.border))
                    .corner_radius(CornerRadius::same(6)),
            )
            .on_hover_text("Select fruit by name, short code, or initials");
        te_resp_opt = Some(te);
        btn_resp_opt = Some(btn);
    });

    let (Some(te_resp), Some(btn_resp)) = (te_resp_opt, btn_resp_opt) else {
        return changed;
    };

    // Show all active fruits if input is empty or already matches an exact fruit name (unless actively editing).
    let trimmed_input = commodity_text.trim();
    let is_exact_match = active
        .iter()
        .any(|c| c.name.eq_ignore_ascii_case(trimmed_input));
    let query = if is_exact_match && !te_resp.changed() {
        ""
    } else {
        trimmed_input
    };

    let mut filtered: Vec<(&Commodity, u8)> = active
        .iter()
        .copied()
        .filter(|c| matches_query(query, &c.name, c.code.as_deref()))
        .map(|c| (c, rank_match(query, &c.name, c.code.as_deref())))
        .collect();
    filtered.sort_by(|a, b| {
        a.1.cmp(&b.1)
            .then_with(|| a.0.name.to_lowercase().cmp(&b.0.name.to_lowercase()))
    });

    let mut should_close = false;
    let mut picked: Option<&Commodity> = None;

    // Autofill top match on Enter or Tab while typing a partial name/code.
    if !trimmed_input.is_empty()
        && !is_exact_match
        && (te_resp.has_focus() || te_resp.lost_focus())
        && ui.input(|i| i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Tab))
        && let Some((top, _)) = filtered.first()
    {
        picked = Some(*top);
        should_close = true;
    }

    let popup_w = width.max(240.0);
    Popup::from_toggle_button_response(&btn_resp)
        .id(popup_id)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .width(popup_w)
        .show(|ui| {
            ui.set_min_width(popup_w - 8.0);
            egui::ScrollArea::vertical()
                .max_height(220.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    if filtered.is_empty() {
                        ui.label(
                            RichText::new("No matching fruits.")
                                .size(12.0)
                                .color(p.text_muted),
                        );
                    } else {
                        for (c, _) in filtered.iter().take(50) {
                            let is_sel = commodity_text.eq_ignore_ascii_case(&c.name);
                            let unit_tag = format!("per {}", c.unit.as_str());
                            if picker_row_button(
                                ui,
                                is_sel,
                                c.code.as_deref(),
                                &c.name,
                                Some(&unit_tag),
                                p,
                            ) {
                                picked = Some(*c);
                                should_close = true;
                            }
                        }
                    }
                });
        });

    if let Some(c) = picked {
        *commodity_text = c.name.clone();
        changed = true;
        if let Some(rt) = rate_text {
            let trimmed = rt.trim();
            if (trimmed.is_empty() || trimmed == "0" || trimmed == "0.00")
                && c.default_rate > rust_decimal::Decimal::ZERO
            {
                *rt = format!("{:.2}", c.default_rate);
            }
        }
    }

    if should_close {
        Popup::close_id(ui.ctx(), popup_id);
    }

    changed
}

/// Live-filtering dropdown for Sale lines showing fruits currently in inventory,
/// along with their lot number, supplier, purchase date, purchase rate, and remaining qty.
pub fn inventory_fruit_picker(
    ui: &mut egui::Ui,
    id_salt: &str,
    commodity_text: &mut String,
    lot_text: &mut String,
    inventory_lots: &[counts_core::InventoryLot],
    width: f32,
    p: Palette,
) -> Option<counts_core::InventoryLot> {
    let base_id = ui.make_persistent_id(id_salt);
    let popup_id = base_id.with("inv_popup");

    let btn_w = 24.0;
    let text_w = (width - btn_w - 4.0).max(80.0);

    let mut te_resp_opt = None;
    let mut btn_resp_opt = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let te = ui.add_sized(
            [text_w, 26.0],
            egui::TextEdit::singleline(commodity_text).hint_text("Stock fruit / lot..."),
        );
        if te.changed() || te.gained_focus() {
            Popup::open_id(ui.ctx(), popup_id);
        }
        let btn = ui
            .add_sized(
                [btn_w, 26.0],
                egui::Button::new(RichText::new("▾").size(12.0).color(p.text_primary))
                    .fill(p.bg_card)
                    .stroke(Stroke::new(1.0, p.border))
                    .corner_radius(CornerRadius::same(6)),
            )
            .on_hover_text("Select from fruits currently in inventory");
        te_resp_opt = Some(te);
        btn_resp_opt = Some(btn);
    });

    let (Some(te_resp), Some(btn_resp)) = (te_resp_opt, btn_resp_opt) else {
        return None;
    };

    let trimmed = commodity_text.trim();
    let is_exact_match = inventory_lots
        .iter()
        .any(|l| l.commodity_name.eq_ignore_ascii_case(trimmed));
    let query_lc = if is_exact_match && !te_resp.changed() {
        String::new()
    } else {
        trimmed.to_lowercase()
    };

    let filtered: Vec<&counts_core::InventoryLot> = inventory_lots
        .iter()
        .filter(|l| {
            if query_lc.is_empty() {
                return true;
            }
            l.commodity_name.to_lowercase().contains(&query_lc)
                || l.lot_no
                    .as_deref()
                    .unwrap_or("")
                    .to_lowercase()
                    .contains(&query_lc)
                || l.supplier_name.to_lowercase().contains(&query_lc)
        })
        .collect();

    let mut should_close = false;
    let mut picked: Option<counts_core::InventoryLot> = None;

    if !trimmed.is_empty()
        && !is_exact_match
        && (te_resp.has_focus() || te_resp.lost_focus())
        && ui.input(|i| i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Tab))
        && let Some(top) = filtered.first()
    {
        picked = Some((*top).clone());
        should_close = true;
    }

    let popup_w = width.max(460.0);
    Popup::from_toggle_button_response(&btn_resp)
        .id(popup_id)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .width(popup_w)
        .show(|ui| {
            ui.set_min_width(popup_w - 8.0);
            egui::ScrollArea::vertical()
                .max_height(240.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    if filtered.is_empty() {
                        ui.label(
                            RichText::new("No matching stock in inventory.")
                                .size(12.0)
                                .color(p.text_muted),
                        );
                    } else {
                        for lot in filtered.iter().take(50) {
                            let is_sel = commodity_text.eq_ignore_ascii_case(&lot.commodity_name)
                                && (lot_text.trim().is_empty()
                                    || lot
                                        .lot_no
                                        .as_deref()
                                        .unwrap_or("")
                                        .eq_ignore_ascii_case(lot_text.trim()));
                            let rem_str = if lot.remaining_weight > rust_decimal::Decimal::ZERO {
                                format!(
                                    "{} pkg / {} kg",
                                    lot.remaining_pkgs,
                                    lot.remaining_weight.normalize()
                                )
                            } else {
                                format!("{} pkg", lot.remaining_pkgs)
                            };
                            let meta = format!(
                                "{} • {} • Buy ₹{} • Rem: {}",
                                lot.supplier_name,
                                lot.purchase_date.format("%d-%m-%Y"),
                                counts_core::format_inr_plain(lot.purchase_rate),
                                rem_str
                            );
                            if picker_row_button(
                                ui,
                                is_sel,
                                lot.lot_no.as_deref(),
                                &lot.commodity_name,
                                Some(&meta),
                                p,
                            ) {
                                picked = Some((*lot).clone());
                                should_close = true;
                            }
                        }
                    }
                });
        });

    if let Some(ref lot) = picked {
        *commodity_text = lot.commodity_name.clone();
        if let Some(ref ln) = lot.lot_no {
            *lot_text = ln.clone();
        }
    }

    if should_close {
        Popup::close_id(ui.ctx(), popup_id);
    }

    picked
}

fn picker_row_button(
    ui: &mut egui::Ui,
    selected: bool,
    code: Option<&str>,
    name: &str,
    meta: Option<&str>,
    p: Palette,
) -> bool {
    let row_w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(row_w, 26.0), egui::Sense::click());
    let hovered = resp.hovered();
    if selected || hovered {
        let bg = if selected {
            Color32::from_rgba_unmultiplied(p.accent.r(), p.accent.g(), p.accent.b(), 36)
        } else {
            p.bg_subtle
        };
        ui.painter().rect_filled(rect, CornerRadius::same(5), bg);
    }

    let mut x = rect.left() + 6.0;
    let cy = rect.center().y;

    if let Some(c) = code.map(str::trim).filter(|s| !s.is_empty()) {
        let badge_text = c.to_uppercase();
        let galley = ui.painter().layout_no_wrap(
            badge_text,
            egui::FontId::monospace(10.5),
            if selected { p.accent } else { p.text_primary },
        );
        let bw = galley.size().x + 10.0;
        let brect = egui::Rect::from_center_size(
            egui::pos2(x + bw * 0.5, cy),
            egui::vec2(bw, 17.0),
        );
        ui.painter().rect_filled(brect, CornerRadius::same(4), p.bg_subtle);
        ui.painter().rect_stroke(
            brect,
            CornerRadius::same(4),
            Stroke::new(0.8, p.border),
            egui::StrokeKind::Inside,
        );
        ui.painter().galley(
            egui::pos2(brect.left() + 5.0, cy - galley.size().y * 0.5),
            galley,
            p.text_primary,
        );
        x = brect.right() + 7.0;
    }

    let name_color = if selected { p.accent } else { p.text_primary };
    let max_meta_w = if meta.is_some() { 78.0 } else { 8.0 };
    let name_str = truncate_chars(name, (((rect.right() - x - max_meta_w) / 6.8) as usize).max(8));
    let name_font = if selected {
        egui::FontId::new(12.5, egui::FontFamily::Name(crate::theme::FONT_SEMIBOLD.into()))
    } else {
        egui::FontId::proportional(12.5)
    };
    let name_galley = ui.painter().layout_no_wrap(name_str, name_font, name_color);
    ui.painter().galley(
        egui::pos2(x, cy - name_galley.size().y * 0.5),
        name_galley,
        name_color,
    );

    if let Some(m) = meta {
        let mg = ui.painter().layout_no_wrap(
            m.to_string(),
            egui::FontId::proportional(11.0),
            p.text_muted,
        );
        ui.painter().galley(
            egui::pos2(rect.right() - 6.0 - mg.size().x, cy - mg.size().y * 0.5),
            mg,
            p.text_muted,
        );
    }

    resp.clicked()
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    let mut chars = s.chars();
    let head: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{head}…")
    } else {
        head
    }
}

/// Shared KPI summary card used across all dashboard and register views.
pub fn kpi_card(
    ui: &mut egui::Ui,
    title: &str,
    value: &str,
    subtitle: &str,
    accent: Color32,
    p: Palette,
) {
    egui::Frame::new()
        .fill(p.bg_card)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(egui::Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.set_min_height(66.0);
            ui.label(RichText::new(title).size(11.0).color(p.text_muted));
            ui.add_space(2.0);
            ui.label(crate::theme::semibold_text(value, 17.5, accent));
            ui.label(RichText::new(subtitle).size(10.5).color(p.text_muted));
        });
}

/// Live-filtering dropdown + Tab/Enter autofill for Voucher / Journal narrations.
/// Merges firm presets with `counts_core::DEFAULT_NARRATION_PRESETS` and still permits any free text.
pub fn narration_picker(
    ui: &mut egui::Ui,
    id_salt: &str,
    narration: &mut String,
    presets: &[String],
    width: f32,
    hint: &str,
    p: Palette,
) -> bool {
    let mut merged: Vec<String> = Vec::with_capacity(
        presets.len() + counts_core::DEFAULT_NARRATION_PRESETS.len(),
    );
    for item in presets
        .iter()
        .map(String::as_str)
        .chain(counts_core::DEFAULT_NARRATION_PRESETS.iter().copied())
    {
        let trimmed = item.trim();
        if !trimmed.is_empty() && !merged.iter().any(|x| x.eq_ignore_ascii_case(trimmed)) {
            merged.push(trimmed.to_string());
        }
    }

    let popup_id = ui.make_persistent_id(("narr_picker_popup", id_salt));
    let mut changed = false;
    let mut te_resp_opt: Option<egui::Response> = None;
    let mut btn_resp_opt: Option<egui::Response> = None;

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        let btn_w = 24.0;
        let input_w = (width - btn_w - 2.0).max(110.0);
        let te = ui.add_sized(
            [input_w, 26.0],
            egui::TextEdit::singleline(narration).hint_text(hint),
        );
        if te.changed() {
            changed = true;
            Popup::open_id(ui.ctx(), popup_id);
        }
        if te.gained_focus() {
            Popup::open_id(ui.ctx(), popup_id);
        }
        let btn = ui
            .add_sized(
                [btn_w, 26.0],
                egui::Button::new(RichText::new("▾").size(12.0).color(p.text_primary))
                    .fill(p.bg_card)
                    .stroke(Stroke::new(1.0, p.border))
                    .corner_radius(CornerRadius::same(6)),
            )
            .on_hover_text("Pick or autofill premade narration");
        te_resp_opt = Some(te);
        btn_resp_opt = Some(btn);
    });

    let (Some(te_resp), Some(btn_resp)) = (te_resp_opt, btn_resp_opt) else {
        return changed;
    };

    let trimmed_input = narration.trim();
    let is_exact = merged.iter().any(|m| m.eq_ignore_ascii_case(trimmed_input));
    let query = if is_exact && !te_resp.changed() {
        ""
    } else {
        trimmed_input
    };

    let mut filtered: Vec<(&str, u8)> = merged
        .iter()
        .map(String::as_str)
        .filter(|txt| matches_query(query, txt, None))
        .map(|txt| (txt, rank_match(query, txt, None)))
        .collect();
    filtered.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.cmp(b.0)));

    let mut should_close = false;
    let mut picked: Option<String> = None;

    if !trimmed_input.is_empty()
        && !is_exact
        && (te_resp.has_focus() || te_resp.lost_focus())
        && ui.input(|i| i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Tab))
        && let Some((top, _)) = filtered.first()
    {
        picked = Some((*top).to_string());
        should_close = true;
    }

    let popup_w = width.max(260.0);
    Popup::from_toggle_button_response(&btn_resp)
        .id(popup_id)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .width(popup_w)
        .show(|ui| {
            ui.set_min_width(popup_w - 8.0);
            egui::ScrollArea::vertical()
                .max_height(210.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    if filtered.is_empty() {
                        ui.label(
                            RichText::new("No matching presets — custom text will be saved.")
                                .size(11.5)
                                .color(p.text_muted),
                        );
                    } else {
                        for (txt, _) in filtered.iter().take(40) {
                            let is_sel = narration.eq_ignore_ascii_case(txt);
                            if picker_row_button(ui, is_sel, None, txt, None, p) {
                                picked = Some((*txt).to_string());
                                should_close = true;
                            }
                        }
                    }
                });
        });

    if let Some(val) = picked {
        *narration = val;
        changed = true;
    }
    if should_close {
        Popup::close_id(ui.ctx(), popup_id);
    }

    changed
}
