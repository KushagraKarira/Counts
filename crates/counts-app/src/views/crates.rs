use crate::theme::Palette;
use chrono::NaiveDate;
use counts_core::{
    CrateMovement, CrateMovementStatus, CrateMovementType, CrateType, NewCrateMovementRequest,
    Party, format_inr, parse_amount,
};
use counts_db::{CrateSnapshot, CrateTypeFormRequest};
use counts_print::PageSize;
use eframe::egui::{self, Color32, RichText};
use egui_extras::{Column, TableBuilder};
use rust_decimal::Decimal;
use uuid::Uuid;

pub enum CratesAction {
    None,
    Refresh,
    PostMovement(NewCrateMovementRequest),
    CreateCrateType(CrateTypeFormRequest),
    VoidMovement { movement_id: Uuid, reason: String },
    ExportBalancePdf(PageSize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CratesSubTab {
    Balances,
    Movements,
}

pub struct CratesState {
    pub sub_tab: CratesSubTab,
    pub search: String,
    pub filter_type: Option<CrateMovementType>,
    pub show_voided: bool,
    pub only_pending: bool,

    // Quick movement entry
    pub entry_open: bool,
    pub movement_type: CrateMovementType,
    pub party_id: Option<Uuid>,
    pub crate_type_id: Option<Uuid>,
    pub qty_text: String,
    pub deposit_text: String,
    pub notes: String,
    pub form_error: Option<String>,

    // New crate type modal
    pub type_modal_open: bool,
    pub new_type_code: String,
    pub new_type_name: String,
    pub new_type_rate: String,
    pub type_modal_error: Option<String>,

    // Void modal
    pub void_target: Option<CrateMovement>,
    pub void_reason: String,
}

impl Default for CratesState {
    fn default() -> Self {
        Self {
            sub_tab: CratesSubTab::Balances,
            search: String::new(),
            filter_type: None,
            show_voided: true,
            only_pending: true,
            entry_open: true,
            movement_type: CrateMovementType::Issued,
            party_id: None,
            crate_type_id: None,
            qty_text: String::new(),
            deposit_text: String::new(),
            notes: String::new(),
            form_error: None,
            type_modal_open: false,
            new_type_code: String::new(),
            new_type_name: String::new(),
            new_type_rate: "0.00".to_string(),
            type_modal_error: None,
            void_target: None,
            void_reason: String::new(),
        }
    }
}

impl CratesState {
    pub fn ensure_default_crate(&mut self, crate_types: &[CrateType]) {
        if self.crate_type_id.is_none()
            && let Some(first) = crate_types.first()
        {
            self.crate_type_id = Some(first.id);
            self.deposit_text = format!("{:.2}", first.deposit_rate);
        }
    }

    pub fn clear_entry(&mut self) {
        self.qty_text.clear();
        self.notes.clear();
        self.form_error = None;
    }
}

pub fn show(
    ui: &mut egui::Ui,
    today: NaiveDate,
    parties: &[Party],
    snap: &CrateSnapshot,
    state: &mut CratesState,
    operator_name: &str,
    workstation: &str,
    can_write: bool,
    p: Palette,
) -> CratesAction {
    state.ensure_default_crate(&snap.crate_types);
    if !can_write {
        state.entry_open = false;
        state.type_modal_open = false;
        state.void_target = None;
    }
    let mut action = CratesAction::None;

    // Header
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Crates / Box / Bardana").size(22.0).strong());
                if !can_write {
                    ui.label(
                        RichText::new("  •  Read-only (emp)")
                            .size(12.0)
                            .strong()
                            .color(p.udhaar),
                    );
                }
            });
            ui.label(
                RichText::new(
                    "Track returnable plastic crates, wooden boxes, cartons & gunny bags per party",
                )
                .size(12.0)
                .color(p.text_muted),
            );
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("A5 PDF").clicked() {
                action = CratesAction::ExportBalancePdf(PageSize::A5);
            }
            if ui
                .add(egui::Button::new("Export A4 PDF").fill(p.accent))
                .clicked()
            {
                action = CratesAction::ExportBalancePdf(PageSize::A4);
            }
            if can_write && ui.button("+ Crate Type").clicked() {
                state.type_modal_error = None;
                state.type_modal_open = true;
            }
            if ui.button("Refresh").clicked() {
                action = CratesAction::Refresh;
            }
        });
    });

    ui.add_space(10.0);

    // KPI cards
    let card_w = ((ui.available_width() - 40.0) / 5.0).max(135.0);
    ui.horizontal(|ui| {
        kpi_card(
            ui,
            card_w,
            "Pending Empties Out",
            &format!("{} pcs", snap.summary.total_pending),
            "Returnable balance",
            p.udhaar,
            p,
        );
        kpi_card(
            ui,
            card_w,
            "Est. Deposit Held",
            &format_inr(snap.summary.total_deposit_value),
            "At current deposit rates",
            p.accent,
            p,
        );
        kpi_card(
            ui,
            card_w,
            "Parties Holding",
            &snap.summary.parties_holding.to_string(),
            "Active holders",
            p.text_primary,
            p,
        );
        kpi_card(
            ui,
            card_w,
            "Issued Today",
            &format!("+{}", snap.summary.issued_today),
            "Given out",
            p.outflow,
            p,
        );
        kpi_card(
            ui,
            card_w,
            "Returned Today",
            &format!("-{}", snap.summary.returned_today),
            "Received back",
            p.inflow,
            p,
        );
    });

    ui.add_space(10.0);

    // Quick Movement Entry (write roles only)
    if can_write {
        egui::Frame::new()
            .fill(p.bg_card)
            .stroke(egui::Stroke::new(1.0, p.border))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(egui::Margin::same(12))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let lbl = if state.entry_open {
                        "▼ Record Crate / Bardana Movement"
                    } else {
                        "▶ Record Crate / Bardana Movement"
                    };
                    if ui
                        .selectable_label(false, RichText::new(lbl).strong().size(14.0))
                        .clicked()
                    {
                        state.entry_open = !state.entry_open;
                    }
                    ui.label(
                        RichText::new("F7 Crates / Bardana  •  Updates pending counts immediately")
                            .size(11.0)
                            .color(p.text_muted),
                    );
                });

            if state.entry_open {
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    for mt in CrateMovementType::ALL {
                        if ui
                            .selectable_label(state.movement_type == mt, mt.label())
                            .clicked()
                        {
                            state.movement_type = mt;
                        }
                    }
                });

                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label("Party:");
                    let p_label = state
                        .party_id
                        .and_then(|id| parties.iter().find(|pt| pt.id == id))
                        .map(|pt| pt.name.as_str())
                        .unwrap_or("Select party...");
                    egui::ComboBox::from_id_salt("crate_party_sel")
                        .selected_text(p_label)
                        .width(185.0)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut state.party_id, None, "— Select —");
                            for pt in parties {
                                ui.selectable_value(
                                    &mut state.party_id,
                                    Some(pt.id),
                                    format!("{} ({})", pt.name, pt.party_type.label()),
                                );
                            }
                        });

                    ui.label("Crate / Box:");
                    let c_label = state
                        .crate_type_id
                        .and_then(|id| snap.crate_types.iter().find(|c| c.id == id))
                        .map(|c| c.name.as_str())
                        .unwrap_or("Select crate...");
                    egui::ComboBox::from_id_salt("crate_type_sel")
                        .selected_text(c_label)
                        .width(185.0)
                        .show_ui(ui, |ui| {
                            for ct in &snap.crate_types {
                                if ui
                                    .selectable_value(&mut state.crate_type_id, Some(ct.id), &ct.name)
                                    .clicked()
                                {
                                    state.deposit_text = format!("{:.2}", ct.deposit_rate);
                                }
                            }
                        });

                    ui.label("Qty:");
                    ui.add(
                        egui::TextEdit::singleline(&mut state.qty_text)
                            .desired_width(64.0)
                            .hint_text("0"),
                    );

                    ui.label("Deposit (₹/pc):");
                    ui.add(
                        egui::TextEdit::singleline(&mut state.deposit_text)
                            .desired_width(78.0)
                            .hint_text("0.00"),
                    );

                    ui.label("Note:");
                    ui.add(
                        egui::TextEdit::singleline(&mut state.notes)
                            .desired_width(185.0)
                            .hint_text("Tempo / lot / remark"),
                    );

                    if ui
                        .add(egui::Button::new(RichText::new("Record").strong()).fill(p.accent))
                        .clicked()
                    {
                        match (state.party_id, state.crate_type_id) {
                            (None, _) => {
                                state.form_error = Some("Please select a party.".into());
                            }
                            (_, None) => {
                                state.form_error = Some("Please select a crate/box type.".into());
                            }
                            (Some(pid), Some(cid)) => {
                                let qty_opt = state.qty_text.trim().parse::<i32>().ok().filter(|&q| q > 0);
                                let rate_res = if state.deposit_text.trim().is_empty() {
                                    Ok(Decimal::ZERO)
                                } else {
                                    parse_amount(&state.deposit_text)
                                };
                                match (qty_opt, rate_res) {
                                    (None, _) => {
                                        state.form_error = Some(
                                            "Quantity must be a positive whole number.".into(),
                                        );
                                    }
                                    (_, Err(e)) => {
                                        state.form_error =
                                            Some(format!("Invalid deposit rate: {e}"));
                                    }
                                    (Some(qty), Ok(rate)) => {
                                        let pname = parties
                                            .iter()
                                            .find(|pt| pt.id == pid)
                                            .map(|pt| pt.name.clone())
                                            .unwrap_or_default();
                                        let cname = snap
                                            .crate_types
                                            .iter()
                                            .find(|c| c.id == cid)
                                            .map(|c| c.name.clone())
                                            .unwrap_or_default();

                                        action = CratesAction::PostMovement(NewCrateMovementRequest {
                                            movement_date: today,
                                            party_id: pid,
                                            party_name: pname,
                                            crate_type_id: cid,
                                            crate_type_name: cname,
                                            movement_type: state.movement_type,
                                            quantity: qty,
                                            deposit_rate: rate,
                                            trade_id: None,
                                            notes: state.notes.trim().to_string(),
                                            created_by: operator_name.to_string(),
                                            workstation: Some(workstation.to_string()),
                                        });
                                    }
                                }
                            }
                        }
                    }
                });

                if let Some(ref err) = state.form_error {
                    ui.add_space(4.0);
                    ui.label(RichText::new(err).color(p.outflow).size(12.0));
                }
            }
        });
    }

    ui.add_space(10.0);

    // Sub-tabs + search / filters
    ui.horizontal_wrapped(|ui| {
        if ui
            .selectable_label(state.sub_tab == CratesSubTab::Balances, "Pending Balances")
            .clicked()
        {
            state.sub_tab = CratesSubTab::Balances;
        }
        if ui
            .selectable_label(state.sub_tab == CratesSubTab::Movements, "Movement Log")
            .clicked()
        {
            state.sub_tab = CratesSubTab::Movements;
        }
        ui.separator();
        ui.add(
            egui::TextEdit::singleline(&mut state.search)
                .desired_width(220.0)
                .hint_text("Search party, crate, note..."),
        );
        ui.separator();
        if state.sub_tab == CratesSubTab::Balances {
            ui.checkbox(&mut state.only_pending, "Pending only (> 0)");
        } else {
            if ui
                .selectable_label(state.filter_type.is_none(), "All")
                .clicked()
            {
                state.filter_type = None;
            }
            for mt in CrateMovementType::ALL {
                if ui
                    .selectable_label(state.filter_type == Some(mt), mt.short_label())
                    .clicked()
                {
                    state.filter_type = Some(mt);
                }
            }
            ui.checkbox(&mut state.show_voided, "Show voided");
        }
    });

    ui.add_space(6.0);

    let q = state.search.trim().to_lowercase();

    // Table card
    egui::Frame::new()
        .fill(p.bg_card)
        .stroke(egui::Stroke::new(1.0, p.border))
        .corner_radius(egui::CornerRadius::same(8))
        .inner_margin(egui::Margin::same(8))
        .show(ui, |ui| match state.sub_tab {
            CratesSubTab::Balances => {
                let rows: Vec<_> = snap
                    .balances
                    .iter()
                    .filter(|b| {
                        if state.only_pending && b.pending_qty <= 0 {
                            return false;
                        }
                        if !q.is_empty() {
                            let hay = format!("{} {}", b.party_name, b.crate_type_name).to_lowercase();
                            if !hay.contains(&q) {
                                return false;
                            }
                        }
                        true
                    })
                    .collect();

                if rows.is_empty() {
                    ui.add_space(28.0);
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new("No crate/bardana balances match this filter.")
                                .color(p.text_muted),
                        );
                    });
                    ui.add_space(28.0);
                    return;
                }

                TableBuilder::new(ui)
                    .id_salt("crate_balances_table")
                    .striped(true)
                    .resizable(true)
                    .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                    .column(Column::initial(185.0).at_least(120.0)) // Party
                    .column(Column::initial(110.0).at_least(86.0)) // Type
                    .column(Column::remainder().at_least(150.0)) // Crate type
                    .column(Column::initial(78.0).at_least(64.0)) // Issued
                    .column(Column::initial(78.0).at_least(64.0)) // Returned
                    .column(Column::initial(74.0).at_least(60.0)) // Lost
                    .column(Column::initial(92.0).at_least(76.0)) // Pending
                    .column(Column::initial(120.0).at_least(96.0)) // Deposit
                    .column(Column::initial(96.0).at_least(80.0)) // Action
                    .header(26.0, |mut h| {
                        for lbl in [
                            "Party",
                            "Role",
                            "Crate / Box / Bag",
                            "Issued",
                            "Returned",
                            "Lost",
                            "Pending",
                            "Deposit (₹)",
                            "Quick",
                        ] {
                            h.col(|ui| {
                                ui.label(RichText::new(lbl).strong().size(12.0));
                            });
                        }
                    })
                    .body(|mut body| {
                        for b in rows {
                            body.row(30.0, |mut r| {
                                r.col(|ui| {
                                    ui.label(RichText::new(&b.party_name).strong().size(12.5));
                                });
                                r.col(|ui| {
                                    ui.label(
                                        RichText::new(b.party_type.label())
                                            .size(11.5)
                                            .color(p.text_muted),
                                    );
                                });
                                r.col(|ui| {
                                    ui.label(RichText::new(&b.crate_type_name).size(12.0));
                                });
                                r.col(|ui| {
                                    ui.label(RichText::new(b.issued_qty.to_string()).monospace());
                                });
                                r.col(|ui| {
                                    ui.label(
                                        RichText::new(b.returned_qty.to_string())
                                            .monospace()
                                            .color(p.inflow),
                                    );
                                });
                                r.col(|ui| {
                                    ui.label(
                                        RichText::new(b.lost_qty.to_string())
                                            .monospace()
                                            .color(p.text_muted),
                                    );
                                });
                                r.col(|ui| {
                                    let col = if b.pending_qty > 0 {
                                        p.udhaar
                                    } else {
                                        p.inflow
                                    };
                                    ui.label(
                                        RichText::new(b.pending_qty.to_string())
                                            .monospace()
                                            .strong()
                                            .color(col),
                                    );
                                });
                                r.col(|ui| {
                                    ui.label(
                                        RichText::new(format_inr(b.deposit_value))
                                            .monospace()
                                            .color(p.accent),
                                    );
                                });
                                r.col(|ui| {
                                    if can_write && b.pending_qty > 0 && ui.small_button("Return").clicked() {
                                        state.entry_open = true;
                                        state.movement_type = CrateMovementType::Returned;
                                        state.party_id = Some(b.party_id);
                                        state.crate_type_id = Some(b.crate_type_id);
                                        state.qty_text = b.pending_qty.to_string();
                                        state.deposit_text = format!("{:.2}", b.deposit_rate);
                                    }
                                });
                            });
                        }
                    });
            }
            CratesSubTab::Movements => {
                let rows: Vec<_> = snap
                    .movements
                    .iter()
                    .filter(|m| {
                        if !state.show_voided && m.status == CrateMovementStatus::Voided {
                            return false;
                        }
                        if let Some(ft) = state.filter_type
                            && m.movement_type != ft
                        {
                            return false;
                        }
                        if !q.is_empty() {
                            let hay = format!(
                                "{} {} {} {}",
                                m.display_number(),
                                m.party_name,
                                m.crate_type_name,
                                m.notes
                            )
                            .to_lowercase();
                            if !hay.contains(&q) {
                                return false;
                            }
                        }
                        true
                    })
                    .collect();

                if rows.is_empty() {
                    ui.add_space(28.0);
                    ui.vertical_centered(|ui| {
                        ui.label(RichText::new("No movements found.").color(p.text_muted));
                    });
                    ui.add_space(28.0);
                    return;
                }

                TableBuilder::new(ui)
                    .id_salt("crate_movements_table")
                    .striped(true)
                    .resizable(true)
                    .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                    .column(Column::initial(88.0).at_least(76.0)) // Ref No
                    .column(Column::initial(86.0).at_least(76.0)) // Date
                    .column(Column::initial(88.0).at_least(74.0)) // Type
                    .column(Column::initial(160.0).at_least(110.0)) // Party
                    .column(Column::initial(160.0).at_least(110.0)) // Crate
                    .column(Column::initial(72.0).at_least(58.0)) // Qty
                    .column(Column::remainder().at_least(120.0)) // Notes
                    .column(Column::initial(72.0).at_least(60.0)) // Action
                    .header(26.0, |mut h| {
                        for lbl in [
                            "Entry #",
                            "Date",
                            "Type",
                            "Party",
                            "Crate / Box",
                            "Qty",
                            "Notes",
                            "Action",
                        ] {
                            h.col(|ui| {
                                ui.label(RichText::new(lbl).strong().size(12.0));
                            });
                        }
                    })
                    .body(|mut body| {
                        for m in rows {
                            let voided = m.status == CrateMovementStatus::Voided;
                            body.row(28.0, |mut r| {
                                r.col(|ui| {
                                    let rt = RichText::new(m.display_number()).monospace().size(11.5);
                                    ui.label(if voided {
                                        rt.strikethrough().color(p.text_muted)
                                    } else {
                                        rt
                                    });
                                });
                                r.col(|ui| {
                                    ui.label(
                                        RichText::new(m.movement_date.format("%d-%m-%Y").to_string())
                                            .size(11.5),
                                    );
                                });
                                r.col(|ui| {
                                    let col = match m.movement_type {
                                        CrateMovementType::Issued | CrateMovementType::Opening => {
                                            p.udhaar
                                        }
                                        CrateMovementType::Returned => p.inflow,
                                        CrateMovementType::LostDamaged => p.outflow,
                                    };
                                    ui.label(
                                        RichText::new(m.movement_type.short_label())
                                            .color(if voided { p.text_muted } else { col })
                                            .strong()
                                            .size(11.5),
                                    );
                                });
                                r.col(|ui| {
                                    ui.label(RichText::new(&m.party_name).size(12.0));
                                });
                                r.col(|ui| {
                                    ui.label(RichText::new(&m.crate_type_name).size(12.0));
                                });
                                r.col(|ui| {
                                    let signed = m.movement_type.signed_qty(m.quantity);
                                    let txt = if signed >= 0 {
                                        format!("+{signed}")
                                    } else {
                                        format!("{signed}")
                                    };
                                    let rt = RichText::new(txt).monospace().strong();
                                    ui.label(if voided {
                                        rt.strikethrough().color(p.text_muted)
                                    } else {
                                        rt
                                    });
                                });
                                r.col(|ui| {
                                    let note = if voided {
                                        format!("[VOIDED] {}", m.notes)
                                    } else {
                                        m.notes.clone()
                                    };
                                    ui.label(RichText::new(note).color(p.text_muted).size(11.5));
                                });
                                r.col(|ui| {
                                    if can_write && !voided && ui.small_button("Void").clicked() {
                                        state.void_target = Some(m.clone());
                                        state.void_reason.clear();
                                    }
                                });
                            });
                        }
                    });
            }
        });

    // Add Crate Type modal
    if state.type_modal_open {
        let mut open = true;
        egui::Window::new("Add / Update Crate or Bardana Type")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show(ui.ctx(), |ui| {
                egui::Grid::new("new_crate_type_grid")
                    .num_columns(2)
                    .spacing([10.0, 8.0])
                    .show(ui, |ui| {
                        ui.label("Code *");
                        ui.add(
                            egui::TextEdit::singleline(&mut state.new_type_code)
                                .desired_width(140.0)
                                .hint_text("e.g. PL25"),
                        );
                        ui.end_row();
                        ui.label("Name *");
                        ui.add(
                            egui::TextEdit::singleline(&mut state.new_type_name)
                                .desired_width(220.0)
                                .hint_text("e.g. Plastic Crate (25 kg)"),
                        );
                        ui.end_row();
                        ui.label("Deposit Rate (₹)");
                        ui.add(
                            egui::TextEdit::singleline(&mut state.new_type_rate)
                                .desired_width(120.0)
                                .hint_text("150.00"),
                        );
                        ui.end_row();
                    });
                if let Some(ref err) = state.type_modal_error {
                    ui.add_space(4.0);
                    ui.label(RichText::new(err).color(p.outflow).size(12.0));
                }
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(egui::Button::new("Save Crate Type").fill(p.accent))
                        .clicked()
                    {
                        if state.new_type_code.trim().is_empty()
                            || state.new_type_name.trim().is_empty()
                        {
                            state.type_modal_error = Some("Code and name are required.".into());
                        } else {
                            let rate = if state.new_type_rate.trim().is_empty() {
                                Ok(Decimal::ZERO)
                            } else {
                                parse_amount(&state.new_type_rate)
                            };
                            match rate {
                                Ok(r) => {
                                    action = CratesAction::CreateCrateType(CrateTypeFormRequest {
                                        code: state.new_type_code.trim().to_string(),
                                        name: state.new_type_name.trim().to_string(),
                                        deposit_rate: r,
                                    });
                                    state.new_type_code.clear();
                                    state.new_type_name.clear();
                                    state.new_type_rate = "0.00".into();
                                    state.type_modal_open = false;
                                }
                                Err(e) => {
                                    state.type_modal_error = Some(format!("Invalid rate: {e}"));
                                }
                            }
                        }
                    }
                    if ui.button("Cancel").clicked() {
                        state.type_modal_open = false;
                    }
                });
            });
        if !open {
            state.type_modal_open = false;
        }
    }

    // Void modal
    if let Some(target) = state.void_target.clone() {
        let mut open = true;
        egui::Window::new(format!("Void Movement {}", target.display_number()))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show(ui.ctx(), |ui| {
                ui.label("Voiding keeps the entry in history but excludes it from pending counts.");
                ui.add_space(6.0);
                ui.label("Reason (required):");
                ui.add(
                    egui::TextEdit::singleline(&mut state.void_reason)
                        .desired_width(280.0)
                        .hint_text("e.g. Entered wrong quantity"),
                );
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(egui::Button::new("Confirm Void").fill(p.outflow))
                        .clicked()
                        && !state.void_reason.trim().is_empty()
                    {
                        action = CratesAction::VoidMovement {
                            movement_id: target.id,
                            reason: state.void_reason.trim().to_string(),
                        };
                        state.void_target = None;
                    }
                    if ui.button("Cancel").clicked() {
                        state.void_target = None;
                    }
                });
            });
        if !open {
            state.void_target = None;
        }
    }

    action
}

fn kpi_card(
    ui: &mut egui::Ui,
    width: f32,
    title: &str,
    value: &str,
    subtitle: &str,
    accent: Color32,
    p: Palette,
) {
    egui::Frame::new()
        .fill(p.bg_card)
        .stroke(egui::Stroke::new(1.0, p.border))
        .corner_radius(egui::CornerRadius::same(8))
        .inner_margin(egui::Margin::same(12))
        .show(ui, |ui| {
            ui.set_width((width - 24.0).max(105.0));
            ui.label(RichText::new(title).size(11.5).color(p.text_muted));
            ui.add_space(3.0);
            ui.label(RichText::new(value).size(17.0).strong().color(accent));
            ui.add_space(2.0);
            ui.label(RichText::new(subtitle).size(10.5).color(p.text_muted));
        });
}
