use crate::theme::{Palette, bold_text, filled_button, primary_button, semibold_text};
use crate::widgets::searchable_party_picker;
use chrono::{Duration, NaiveDate};
use counts_core::{
    CreditNote, CreditNoteStatus, CreditNoteType, NewCreditNoteRequest, Party, Trade, TradeMode,
    TradeStatus, format_inr, matches_query, parse_amount,
};
use counts_print::PageSize;
use eframe::egui::{self, Color32, CornerRadius, RichText, Stroke};
use egui_extras::{Column, TableBuilder};
use rust_decimal::Decimal;
use uuid::Uuid;

pub enum CreditNotesAction {
    None,
    Refresh,
    Post(NewCreditNoteRequest),
    Void { note_id: Uuid, reason: String },
    ExportPdf { note: CreditNote, size: PageSize },
    ExportCsv(Vec<CreditNote>),
}

pub struct CreditNotesState {
    pub from_date: NaiveDate,
    pub to_date: NaiveDate,
    pub search: String,
    pub show_voided: bool,

    // Form state
    pub note_type: CreditNoteType,
    pub note_date_text: String,
    pub party_id: Option<Uuid>,
    pub original_trade_id: Option<Uuid>,
    pub amount_text: String,
    pub reason: String,
    pub notes: String,
    pub form_error: Option<String>,

    // Void modal
    pub void_target: Option<CreditNote>,
    pub void_reason: String,
}

impl CreditNotesState {
    pub fn new(today: NaiveDate) -> Self {
        let from_date = today - Duration::days(30);
        Self {
            from_date,
            to_date: today,
            search: String::new(),
            show_voided: true,
            note_type: CreditNoteType::SaleReturn,
            note_date_text: today.format("%Y-%m-%d").to_string(),
            party_id: None,
            original_trade_id: None,
            amount_text: String::new(),
            reason: String::new(),
            notes: String::new(),
            form_error: None,
            void_target: None,
            void_reason: String::new(),
        }
    }

    pub fn clear_form(&mut self, today: NaiveDate) {
        self.note_date_text = today.format("%Y-%m-%d").to_string();
        self.original_trade_id = None;
        self.amount_text.clear();
        self.reason.clear();
        self.notes.clear();
        self.form_error = None;
    }
}

#[allow(clippy::too_many_arguments)]
pub fn show(
    ui: &mut egui::Ui,
    today: NaiveDate,
    parties: &[Party],
    recent_trades: &[Trade],
    notes_list: &[CreditNote],
    state: &mut CreditNotesState,
    operator_name: &str,
    workstation: &str,
    can_write: bool,
    p: Palette,
) -> CreditNotesAction {
    if !can_write {
        state.void_target = None;
    }
    let mut action = CreditNotesAction::None;

    // Header
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(bold_text("Credit & Debit Notes", 22.0, p.text_primary));
            ui.label(
                RichText::new(
                    "Sale returns, purchase returns, and rate-difference adjustments with double-entry reversal.",
                )
                .size(12.5)
                .color(p.text_muted),
            );
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("Export CSV").clicked() {
                let q = state.search.trim();
                let ql = q.to_lowercase();
                let exported: Vec<CreditNote> = notes_list
                    .iter()
                    .filter(|n| state.show_voided || n.status != CreditNoteStatus::Voided)
                    .filter(|n| {
                        if q.is_empty() {
                            return true;
                        }
                        let party_code = parties
                            .iter()
                            .find(|pt| pt.id == n.party_id)
                            .and_then(|pt| pt.code.as_deref());
                        matches_query(q, &n.party_name, party_code)
                            || n.display_number().to_lowercase().contains(&ql)
                            || n.original_bill_no
                                .as_deref()
                                .is_some_and(|b| b.to_lowercase().contains(&ql))
                            || n.reason.to_lowercase().contains(&ql)
                    })
                    .cloned()
                    .collect();
                action = CreditNotesAction::ExportCsv(exported);
            }
            if ui.button("Refresh").clicked() {
                action = CreditNotesAction::Refresh;
            }
            for (label, days) in [("Today", 0), ("7 Days", 7), ("30 Days", 30), ("90 Days", 90)] {
                let target_from = today - Duration::days(days);
                let active = state.from_date == target_from && state.to_date == today;
                if ui
                    .selectable_label(active, label)
                    .clicked()
                {
                    state.from_date = target_from;
                    state.to_date = today;
                    action = CreditNotesAction::Refresh;
                }
            }
        });
    });

    ui.add_space(10.0);

    // KPI strip
    let mut sale_cn_total = Decimal::ZERO;
    let mut pur_dn_total = Decimal::ZERO;
    let mut active_count = 0usize;
    for n in notes_list {
        if n.status == CreditNoteStatus::Voided {
            continue;
        }
        active_count += 1;
        if n.note_type.is_sale_side() {
            sale_cn_total += n.amount;
        } else {
            pur_dn_total += n.amount;
        }
    }
    let net_adj = pur_dn_total - sale_cn_total;

    ui.columns(3, |cols| {
        kpi_card(
            &mut cols[0],
            "Sale Returns / Credits (CN)",
            &format_inr(sale_cn_total),
            "Reduces receivables & sales",
            p.outflow,
            p,
        );
        kpi_card(
            &mut cols[1],
            "Purchase Returns / Debits (DN)",
            &format_inr(pur_dn_total),
            "Reduces payables & purchases",
            p.inflow,
            p,
        );
        kpi_card(
            &mut cols[2],
            "Net Impact (Posted Notes)",
            &format_inr(net_adj),
            &format!("{active_count} posted notes in period"),
            if net_adj >= Decimal::ZERO {
                p.inflow
            } else {
                p.outflow
            },
            p,
        );
    });

    ui.add_space(12.0);

    // New Note Entry Card (accountant / admin only)
    if can_write {
        egui::Frame::new()
            .fill(p.bg_card)
            .stroke(Stroke::new(1.0, p.border))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(egui::Margin::same(14))
            .show(ui, |ui| {
                ui.label(semibold_text("Issue New Credit / Debit Note", 14.5, p.text_primary));
                ui.add_space(8.0);

                // Row 1: Type, Party, Original Bill, Date
                ui.horizontal_wrapped(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Note Type").size(11.5).color(p.text_muted));
                        egui::ComboBox::from_id_salt("cn_type_sel")
                            .width(195.0)
                            .selected_text(state.note_type.label())
                            .show_ui(ui, |ui| {
                                for nt in CreditNoteType::ALL {
                                    if ui
                                        .selectable_value(&mut state.note_type, nt, nt.label())
                                        .changed()
                                    {
                                        state.original_trade_id = None;
                                    }
                                }
                            });
                    });

                    ui.vertical(|ui| {
                        ui.label(RichText::new("Party (code / name)").size(11.5).color(p.text_muted));
                        if searchable_party_picker(
                            ui,
                            "cn_party_picker",
                            &mut state.party_id,
                            parties,
                            false,
                            "Select party...",
                            260.0,
                            p,
                        ) {
                            state.original_trade_id = None;
                        }
                    });

                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new("Original Bill (optional)")
                                .size(11.5)
                                .color(p.text_muted),
                        );
                        let matching_bills: Vec<&Trade> = match state.party_id {
                            Some(pid) => recent_trades
                                .iter()
                                .filter(|t| {
                                    t.status == TradeStatus::Posted
                                        && if state.note_type.is_sale_side() {
                                            t.buyer_party_id == Some(pid)
                                                && matches!(
                                                    t.trade_mode,
                                                    TradeMode::DirectSale
                                                        | TradeMode::CommissionAgency
                                                )
                                        } else {
                                            t.seller_party_id == Some(pid)
                                                && matches!(
                                                    t.trade_mode,
                                                    TradeMode::DirectPurchase
                                                        | TradeMode::CommissionAgency
                                                )
                                        }
                                })
                                .collect(),
                            None => Vec::new(),
                        };
                        let sel_bill_label = state
                            .original_trade_id
                            .and_then(|tid| matching_bills.iter().find(|t| t.id == tid))
                            .map(|t| {
                                format!(
                                    "{} · {} ({})",
                                    t.display_number(),
                                    t.trade_date.format("%d-%m"),
                                    format_inr(t.net_amount)
                                )
                            })
                            .unwrap_or_else(|| "On-account (no bill link)".to_string());

                        egui::ComboBox::from_id_salt("cn_orig_bill")
                            .width(230.0)
                            .selected_text(sel_bill_label)
                            .show_ui(ui, |ui| {
                                ui.selectable_value(
                                    &mut state.original_trade_id,
                                    None,
                                    "On-account (no bill link)",
                                );
                                for t in matching_bills {
                                    let lbl = format!(
                                        "{} · {} ({})",
                                        t.display_number(),
                                        t.trade_date.format("%d-%m-%y"),
                                        format_inr(t.net_amount)
                                    );
                                    ui.selectable_value(&mut state.original_trade_id, Some(t.id), lbl);
                                }
                            });
                    });

                    ui.vertical(|ui| {
                        ui.label(RichText::new("Date (YYYY-MM-DD)").size(11.5).color(p.text_muted));
                        ui.add_sized(
                            [115.0, 26.0],
                            egui::TextEdit::singleline(&mut state.note_date_text),
                        );
                    });
                });

                ui.add_space(6.0);

                // Row 2: Amount, Reason, Notes, Submit
                ui.horizontal_wrapped(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Amount (₹)").size(11.5).color(p.text_muted));
                        ui.add_sized(
                            [135.0, 26.0],
                            egui::TextEdit::singleline(&mut state.amount_text)
                                .hint_text("0.00"),
                        );
                    });

                    ui.vertical(|ui| {
                        ui.label(RichText::new("Reason").size(11.5).color(p.text_muted));
                        ui.add_sized(
                            [260.0, 26.0],
                            egui::TextEdit::singleline(&mut state.reason)
                                .hint_text("e.g. Damaged boxes, rate allowance"),
                        );
                    });

                    ui.vertical(|ui| {
                        ui.label(RichText::new("Notes (optional)").size(11.5).color(p.text_muted));
                        ui.add_sized(
                            [230.0, 26.0],
                            egui::TextEdit::singleline(&mut state.notes)
                                .hint_text("Internal remark..."),
                        );
                    });

                    ui.vertical(|ui| {
                        ui.label(RichText::new(" ").size(11.5));
                        let btn_label = if state.note_type.is_sale_side() {
                            "Issue Credit Note (CN)"
                        } else {
                            "Issue Debit Note (DN)"
                        };
                        if ui.add_sized([185.0, 28.0], primary_button(btn_label, p)).clicked() {
                            let parsed_date =
                                NaiveDate::parse_from_str(state.note_date_text.trim(), "%Y-%m-%d");
                            let parsed_amt = parse_amount(&state.amount_text);
                            let party_opt = state
                                .party_id
                                .and_then(|id| parties.iter().find(|pt| pt.id == id));

                            match (party_opt, parsed_date, parsed_amt) {
                                (None, _, _) => {
                                    state.form_error = Some("Please select a party.".into());
                                }
                                (_, Err(_), _) => {
                                    state.form_error =
                                        Some("Enter a valid date (YYYY-MM-DD).".into());
                                }
                                (_, _, Err(_)) => {
                                    state.form_error = Some("Enter a valid positive amount.".into());
                                }
                                (Some(_), Ok(_), Ok(a)) if a <= Decimal::ZERO => {
                                    state.form_error = Some("Amount must be greater than zero.".into());
                                }
                                (Some(pt), Ok(d), Ok(amt)) => {
                                    let bill_no = state.original_trade_id.and_then(|tid| {
                                        recent_trades
                                            .iter()
                                            .find(|t| t.id == tid)
                                            .map(Trade::display_number)
                                    });
                                    state.form_error = None;
                                    action = CreditNotesAction::Post(NewCreditNoteRequest {
                                        note_date: d,
                                        note_type: state.note_type,
                                        party_id: pt.id,
                                        party_name: pt.name.clone(),
                                        original_trade_id: state.original_trade_id,
                                        original_bill_no: bill_no,
                                        amount: amt,
                                        reason: state.reason.trim().to_string(),
                                        notes: state.notes.trim().to_string(),
                                        created_by: operator_name.to_string(),
                                        workstation: Some(workstation.to_string()),
                                    });
                                }
                            }
                        }
                    });
                });

                if let Some(ref err) = state.form_error {
                    ui.add_space(6.0);
                    ui.label(RichText::new(err).size(12.0).color(p.outflow));
                }
            });

        ui.add_space(12.0);
    }

    // Filter bar & History Table
    ui.horizontal(|ui| {
        ui.add_sized(
            [280.0, 26.0],
            egui::TextEdit::singleline(&mut state.search)
                .hint_text("Search note #, party code/name, bill #, reason..."),
        );
        ui.checkbox(&mut state.show_voided, "Show voided");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                RichText::new(format!(
                    "{} to {}",
                    state.from_date.format("%d-%m-%Y"),
                    state.to_date.format("%d-%m-%Y")
                ))
                .size(11.5)
                .color(p.text_muted),
            );
        });
    });

    ui.add_space(6.0);

    let filtered: Vec<&CreditNote> = notes_list
        .iter()
        .filter(|n| state.show_voided || n.status != CreditNoteStatus::Voided)
        .filter(|n| {
            let q = state.search.trim();
            if q.is_empty() {
                return true;
            }
            let party_code = parties
                .iter()
                .find(|pt| pt.id == n.party_id)
                .and_then(|pt| pt.code.as_deref());
            matches_query(q, &n.party_name, party_code)
                || n.display_number().to_lowercase().contains(&q.to_lowercase())
                || n.original_bill_no
                    .as_deref()
                    .is_some_and(|b| b.to_lowercase().contains(&q.to_lowercase()))
                || n.reason.to_lowercase().contains(&q.to_lowercase())
        })
        .collect();

    egui::Frame::new()
        .fill(p.bg_card)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(egui::Margin::same(10))
        .show(ui, |ui| {
            let avail_h = ui.available_height().max(220.0);
            TableBuilder::new(ui)
                .striped(true)
                .resizable(true)
                .min_scrolled_height(avail_h)
                .max_scroll_height(avail_h)
                .column(Column::exact(94.0)) // Note #
                .column(Column::exact(84.0)) // Date
                .column(Column::exact(140.0)) // Type
                .column(Column::remainder().at_least(140.0)) // Party
                .column(Column::exact(94.0)) // Bill #
                .column(Column::remainder().at_least(120.0)) // Reason
                .column(Column::exact(110.0)) // Amount
                .column(Column::exact(115.0)) // Actions
                .header(26.0, |mut header| {
                    for lbl in [
                        "Note #",
                        "Date",
                        "Type",
                        "Party",
                        "Orig. Bill",
                        "Reason",
                        "Amount",
                        "Actions",
                    ] {
                        header.col(|ui| {
                            ui.label(semibold_text(lbl, 11.5, p.text_muted));
                        });
                    }
                })
                .body(|mut body| {
                    if filtered.is_empty() {
                        body.row(36.0, |mut row| {
                            row.col(|ui| {
                                ui.label(
                                    RichText::new("No credit or debit notes in this period.")
                                        .size(12.5)
                                        .color(p.text_muted),
                                );
                            });
                            for _ in 0..7 {
                                row.col(|_| {});
                            }
                        });
                    }
                    for note in filtered {
                        let voided = note.status == CreditNoteStatus::Voided;
                        let text_col = if voided { p.text_muted } else { p.text_primary };
                        body.row(30.0, |mut row| {
                            row.col(|ui| {
                                let lbl = if voided {
                                    RichText::new(note.display_number())
                                        .monospace()
                                        .strikethrough()
                                        .color(p.text_muted)
                                } else {
                                    RichText::new(note.display_number())
                                        .monospace()
                                        .color(text_col)
                                };
                                ui.label(lbl);
                            });
                            row.col(|ui| {
                                ui.label(
                                    RichText::new(note.note_date.format("%d-%m-%Y").to_string())
                                        .size(12.0)
                                        .color(text_col),
                                );
                            });
                            row.col(|ui| {
                                let badge_col = if note.note_type.is_sale_side() {
                                    p.outflow
                                } else {
                                    p.inflow
                                };
                                ui.label(
                                    RichText::new(note.note_type.label())
                                        .size(11.5)
                                        .color(if voided { p.text_muted } else { badge_col }),
                                );
                            });
                            row.col(|ui| {
                                ui.label(RichText::new(&note.party_name).size(12.0).color(text_col));
                            });
                            row.col(|ui| {
                                ui.label(
                                    RichText::new(note.original_bill_no.as_deref().unwrap_or("—"))
                                        .monospace()
                                        .size(11.5)
                                        .color(p.text_muted),
                                );
                            });
                            row.col(|ui| {
                                let txt = if voided {
                                    format!(
                                        "VOIDED{}",
                                        note.void_reason
                                            .as_deref()
                                            .filter(|s| !s.is_empty())
                                            .map(|r| format!(" ({r})"))
                                            .unwrap_or_default()
                                    )
                                } else if note.reason.is_empty() {
                                    "—".to_string()
                                } else {
                                    note.reason.clone()
                                };
                                ui.label(RichText::new(txt).size(11.5).color(text_col));
                            });
                            row.col(|ui| {
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        let mut rt = RichText::new(format_inr(note.amount))
                                            .size(12.0)
                                            .color(text_col);
                                        if voided {
                                            rt = rt.strikethrough();
                                        }
                                        ui.label(rt);
                                    },
                                );
                            });
                            row.col(|ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
                                    if ui.small_button("PDF").clicked() {
                                        action = CreditNotesAction::ExportPdf {
                                            note: note.clone(),
                                            size: PageSize::A5,
                                        };
                                    }
                                    if can_write && !voided && ui.small_button("Void").clicked() {
                                        state.void_target = Some(note.clone());
                                        state.void_reason.clear();
                                    }
                                });
                            });
                        });
                    }
                });
        });

    // Void Confirmation Modal
    if let Some(target) = state.void_target.clone() {
        let mut keep_open = true;
        egui::Window::new(format!("Void {}", target.display_number()))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .open(&mut keep_open)
            .show(ui.ctx(), |ui| {
                ui.label(format!(
                    "Void {} for {} ({})? This will reverse its ledger entry and any linked bill allocation.",
                    target.display_number(),
                    target.party_name,
                    format_inr(target.amount)
                ));
                ui.add_space(6.0);
                ui.label(RichText::new("Reason for voiding").size(12.0).color(p.text_muted));
                ui.add_sized(
                    [320.0, 26.0],
                    egui::TextEdit::singleline(&mut state.void_reason)
                        .hint_text("e.g. Entered on wrong party"),
                );
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui.add(filled_button("Confirm Void", p.outflow)).clicked() {
                        action = CreditNotesAction::Void {
                            note_id: target.id,
                            reason: state.void_reason.trim().to_string(),
                        };
                        state.void_target = None;
                    }
                    if ui.button("Cancel").clicked() {
                        state.void_target = None;
                    }
                });
            });
        if !keep_open {
            state.void_target = None;
        }
    }

    action
}

fn kpi_card(
    ui: &mut egui::Ui,
    label: &str,
    value: &str,
    sub: &str,
    accent: Color32,
    p: Palette,
) {
    egui::Frame::new()
        .fill(p.bg_card)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(egui::Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(RichText::new(label).size(11.5).color(p.text_muted));
            ui.label(semibold_text(value, 20.0, accent));
            ui.label(RichText::new(sub).size(11.0).color(p.text_muted));
        });
}
