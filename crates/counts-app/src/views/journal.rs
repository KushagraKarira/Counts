use crate::theme::Palette;
use chrono::{Datelike, Duration, Local, NaiveDate};
use counts_core::{
    Account, JournalLineRequest, ManualJournalRequest, Party, Voucher, VoucherStatus, format_inr,
    format_inr_plain,
};
use eframe::egui::{self, RichText};
use egui_extras::{Column, TableBuilder};
use rust_decimal::Decimal;
use std::str::FromStr;
use uuid::Uuid;

pub enum JournalAction {
    None,
    ChangeDateRange { from: NaiveDate, to: NaiveDate },
    Refresh,
    PostJournal(ManualJournalRequest),
    VoidVoucher { voucher_id: Uuid, reason: String },
    SaveVoucherPdf(Voucher),
    PrintVoucherPdf(Voucher),
}

#[derive(Clone, Default)]
pub struct DraftJournalLine {
    pub account_id: Option<Uuid>,
    pub party_id: Option<Uuid>,
    pub memo: String,
    pub debit_text: String,
    pub credit_text: String,
}

pub struct JournalState {
    pub from_date: NaiveDate,
    pub to_date: NaiveDate,
    pub from_text: String,
    pub to_text: String,
    pub date_error: Option<String>,
    pub search: String,
    pub show_voided: bool,

    // Manual entry form
    pub entry_open: bool,
    pub entry_date_text: String,
    pub reference_no: String,
    pub narration: String,
    pub notes: String,
    pub lines: Vec<DraftJournalLine>,
    pub form_error: Option<String>,

    // Expanded voucher detail & void modal
    pub expanded_id: Option<Uuid>,
    pub void_target: Option<Voucher>,
    pub void_reason: String,

    // Sub-tab & Bank Reconciliation CSV state
    pub sub_tab: JournalSubTab,
    pub bank_account_id: Option<Uuid>,
    pub bank_rows: Vec<counts_core::BankStatementRow>,
    pub bank_error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum JournalSubTab {
    #[default]
    Daybook,
    BankRec,
}

impl Default for JournalState {
    fn default() -> Self {
        let today = Local::now().date_naive();
        let from = NaiveDate::from_ymd_opt(today.year(), today.month(), 1).unwrap_or(today);
        Self {
            from_date: from,
            to_date: today,
            from_text: from.format("%Y-%m-%d").to_string(),
            to_text: today.format("%Y-%m-%d").to_string(),
            date_error: None,
            search: String::new(),
            show_voided: true,
            entry_open: true,
            entry_date_text: today.format("%Y-%m-%d").to_string(),
            reference_no: String::new(),
            narration: String::new(),
            notes: String::new(),
            lines: vec![DraftJournalLine::default(), DraftJournalLine::default()],
            form_error: None,
            expanded_id: None,
            void_target: None,
            void_reason: String::new(),
            sub_tab: JournalSubTab::Daybook,
            bank_account_id: None,
            bank_rows: Vec::new(),
            bank_error: None,
        }
    }
}

impl JournalState {
    pub fn set_dates(&mut self, from: NaiveDate, to: NaiveDate) {
        self.from_date = from;
        self.to_date = to;
        self.from_text = from.format("%Y-%m-%d").to_string();
        self.to_text = to.format("%Y-%m-%d").to_string();
        self.date_error = None;
    }

    pub fn clear_entry(&mut self) {
        self.reference_no.clear();
        self.narration.clear();
        self.notes.clear();
        self.lines = vec![DraftJournalLine::default(), DraftJournalLine::default()];
        self.form_error = None;
    }
}

fn parse_dec(raw: &str) -> Decimal {
    let cleaned = raw.trim().replace(',', "");
    if cleaned.is_empty() {
        return Decimal::ZERO;
    }
    Decimal::from_str(&cleaned).unwrap_or(Decimal::ZERO)
}

#[allow(clippy::too_many_arguments)]
pub fn show(
    ui: &mut egui::Ui,
    accounts: &[Account],
    parties: &[Party],
    journals: &[Voucher],
    bank_vouchers: &[Voucher],
    state: &mut JournalState,
    operator_name: &str,
    workstation: &str,
    can_write: bool,
    p: Palette,
) -> JournalAction {
    if !can_write {
        state.entry_open = false;
        state.void_target = None;
    }

    let mut action = JournalAction::None;

    // Header
    ui.horizontal_wrapped(|ui| {
        ui.vertical(|ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Journal").size(22.0).strong());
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
                RichText::new("Manual balanced double-entry journal vouchers & bank statement CSV reconciliation")
                    .size(12.0)
                    .color(p.text_muted),
            );
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("Refresh").clicked() {
                action = JournalAction::Refresh;
            }
            if can_write && state.sub_tab == JournalSubTab::Daybook {
                let lbl = if state.entry_open {
                    "Hide Form"
                } else {
                    "+ New Journal"
                };
                if ui
                    .add(crate::theme::primary_button(lbl, p))
                    .clicked()
                {
                    state.entry_open = !state.entry_open;
                }
            }
        });
    });

    ui.add_space(6.0);
    ui.horizontal(|ui| {
        if ui
            .selectable_label(state.sub_tab == JournalSubTab::Daybook, "Journal & Daybook")
            .clicked()
        {
            state.sub_tab = JournalSubTab::Daybook;
        }
        if ui
            .selectable_label(
                state.sub_tab == JournalSubTab::BankRec,
                "Bank Reconciliation (CSV)",
            )
            .clicked()
        {
            state.sub_tab = JournalSubTab::BankRec;
        }
    });
    ui.add_space(8.0);

    if state.sub_tab == JournalSubTab::BankRec {
        show_bank_reconciliation(ui, accounts, bank_vouchers, state, p);
        return action;
    }

    // Period presets
    let today = Local::now().date_naive();
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Period:").size(12.0).color(p.text_muted));
        if ui.small_button("Today").clicked() {
            state.set_dates(today, today);
            action = JournalAction::ChangeDateRange { from: today, to: today };
        }
        if ui.small_button("7 Days").clicked() {
            let from = today - Duration::days(6);
            state.set_dates(from, today);
            action = JournalAction::ChangeDateRange { from, to: today };
        }
        if ui.small_button("This Month").clicked() {
            let from = NaiveDate::from_ymd_opt(today.year(), today.month(), 1).unwrap_or(today);
            state.set_dates(from, today);
            action = JournalAction::ChangeDateRange { from, to: today };
        }
        if ui.small_button("This FY").clicked() {
            let yr = if today.month() >= 4 {
                today.year()
            } else {
                today.year() - 1
            };
            let from = NaiveDate::from_ymd_opt(yr, 4, 1).unwrap_or(today);
            state.set_dates(from, today);
            action = JournalAction::ChangeDateRange { from, to: today };
        }
        if ui.small_button("All Time").clicked() {
            let from = NaiveDate::from_ymd_opt(2020, 1, 1).unwrap_or(today);
            state.set_dates(from, today);
            action = JournalAction::ChangeDateRange { from, to: today };
        }
        ui.separator();
        ui.add(
            egui::TextEdit::singleline(&mut state.from_text)
                .desired_width(88.0)
                .hint_text("YYYY-MM-DD"),
        );
        ui.label("to");
        ui.add(
            egui::TextEdit::singleline(&mut state.to_text)
                .desired_width(88.0)
                .hint_text("YYYY-MM-DD"),
        );
        if ui.small_button("Apply").clicked() {
            match (
                NaiveDate::parse_from_str(state.from_text.trim(), "%Y-%m-%d"),
                NaiveDate::parse_from_str(state.to_text.trim(), "%Y-%m-%d"),
            ) {
                (Ok(f), Ok(t)) if f <= t => {
                    state.from_date = f;
                    state.to_date = t;
                    state.date_error = None;
                    action = JournalAction::ChangeDateRange { from: f, to: t };
                }
                _ => {
                    state.date_error = Some("Use valid YYYY-MM-DD dates (From <= To).".into());
                }
            }
        }
    });
    if let Some(ref err) = state.date_error {
        ui.label(RichText::new(err).color(p.outflow).size(11.5));
    }

    ui.add_space(10.0);

    // Manual Journal Entry Card
    if can_write && state.entry_open {
        egui::Frame::new()
            .fill(p.bg_card)
            .stroke(egui::Stroke::new(1.0, p.border))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(egui::Margin::same(14))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Manual Journal Entry").size(15.0).strong());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new("F5 Journal  •  Ctrl+S Save")
                                .size(11.5)
                                .color(p.text_muted),
                        );
                    });
                });
                ui.add_space(8.0);

                ui.horizontal_wrapped(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Date *").size(11.5).color(p.text_muted));
                        crate::theme::date_input_with_picker(
                            ui,
                            "journal_entry_date",
                            &mut state.entry_date_text,
                            98.0,
                        );
                    });
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Reference #").size(11.5).color(p.text_muted));
                        ui.add(
                            egui::TextEdit::singleline(&mut state.reference_no)
                                .desired_width(120.0)
                                .hint_text("Optional"),
                        );
                    });
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Narration *").size(11.5).color(p.text_muted));
                        ui.add(
                            egui::TextEdit::singleline(&mut state.narration)
                                .desired_width(280.0)
                                .hint_text("e.g. Adjustment / discount / expense booking"),
                        );
                    });
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Notes").size(11.5).color(p.text_muted));
                        ui.add(
                            egui::TextEdit::singleline(&mut state.notes)
                                .desired_width(240.0)
                                .hint_text("Optional notes"),
                        );
                    });
                });

                ui.add_space(10.0);

                let mut remove_idx = None;
                let mut total_dr = Decimal::ZERO;
                let mut total_cr = Decimal::ZERO;

                egui::ScrollArea::horizontal().show(ui, |ui| {
                    egui::Grid::new("manual_journal_lines_grid")
                        .num_columns(6)
                        .spacing([6.0, 5.0])
                        .show(ui, |ui| {
                            for h in [
                                "Account *",
                                "Party (optional)",
                                "Memo",
                                "Debit (₹)",
                                "Credit (₹)",
                                "",
                            ] {
                                ui.label(RichText::new(h).size(11.0).strong().color(p.text_muted));
                            }
                            ui.end_row();

                            let line_count = state.lines.len();
                            for (idx, line) in state.lines.iter_mut().enumerate() {
                                let acc_label = line
                                    .account_id
                                    .and_then(|id| accounts.iter().find(|a| a.id == id))
                                    .map(|a| format!("{} — {}", a.code, a.name))
                                    .unwrap_or_else(|| "Select account...".into());
                                egui::ComboBox::from_id_salt(("jv_acc", idx))
                                    .width(220.0)
                                    .selected_text(acc_label)
                                    .show_ui(ui, |ui| {
                                        for a in accounts {
                                            ui.selectable_value(
                                                &mut line.account_id,
                                                Some(a.id),
                                                format!("{} — {}", a.code, a.name),
                                            );
                                        }
                                    });

                                crate::widgets::searchable_party_picker(
                                    ui,
                                    &format!("jv_party_{idx}"),
                                    &mut line.party_id,
                                    parties,
                                    true,
                                    "None",
                                    185.0,
                                    p,
                                );

                                ui.add(
                                    egui::TextEdit::singleline(&mut line.memo)
                                        .desired_width(175.0)
                                        .hint_text("Line memo"),
                                );
                                ui.add(
                                    egui::TextEdit::singleline(&mut line.debit_text)
                                        .desired_width(96.0)
                                        .hint_text("0.00"),
                                );
                                ui.add(
                                    egui::TextEdit::singleline(&mut line.credit_text)
                                        .desired_width(96.0)
                                        .hint_text("0.00"),
                                );

                                total_dr += parse_dec(&line.debit_text);
                                total_cr += parse_dec(&line.credit_text);

                                if line_count > 2 && ui.small_button("X").clicked() {
                                    remove_idx = Some(idx);
                                } else {
                                    ui.label("");
                                }
                                ui.end_row();
                            }
                        });
                });

                if let Some(i) = remove_idx {
                    state.lines.remove(i);
                }

                let diff = total_dr - total_cr;
                let balanced = diff == Decimal::ZERO && total_dr > Decimal::ZERO && state.lines.len() >= 2;

                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    if ui.small_button("+ Add Line").clicked() {
                        state.lines.push(DraftJournalLine::default());
                    }
                    ui.separator();
                    ui.label(
                        RichText::new(format!("Total Dr: {}", format_inr(total_dr)))
                            .monospace()
                            .size(12.0),
                    );
                    ui.label(
                        RichText::new(format!("Total Cr: {}", format_inr(total_cr)))
                            .monospace()
                            .size(12.0),
                    );
                    let diff_color = if balanced { p.inflow } else { p.outflow };
                    let diff_txt = if balanced {
                        "Balanced".to_string()
                    } else {
                        format!("Diff: {}", format_inr(diff.abs()))
                    };
                    ui.label(RichText::new(diff_txt).strong().color(diff_color).size(12.0));

                    ui.add_space(10.0);
                    let ctrl_s = ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::S));
                    let post_bg = if balanced { p.accent } else { p.bg_subtle };
                    let post_btn = crate::theme::filled_button("Post Journal", post_bg)
                        .min_size(egui::vec2(120.0, 28.0));
                    if ui.add_enabled(balanced, post_btn).clicked() || ctrl_s {
                        match build_manual_journal_request(state, operator_name, workstation) {
                            Ok(req) => {
                                state.form_error = None;
                                action = JournalAction::PostJournal(req);
                            }
                            Err(err) => state.form_error = Some(err),
                        }
                    }
                    if ui.button("Clear").clicked() {
                        state.clear_entry();
                    }
                });

                if let Some(ref err) = state.form_error {
                    ui.add_space(6.0);
                    ui.label(RichText::new(err).color(p.outflow).size(12.0));
                }
            });

        ui.add_space(10.0);
    }

    // Filter bar
    ui.horizontal(|ui| {
        ui.label(RichText::new("Previous Journal Vouchers").size(14.5).strong());
        ui.add_space(12.0);
        crate::theme::search_input(
            ui,
            &mut state.search,
            240.0,
            "Search no., narration, notes, ref...",
        );
        ui.checkbox(&mut state.show_voided, "Show voided");
    });

    ui.add_space(6.0);

    let q = state.search.trim().to_lowercase();
    let rows: Vec<&Voucher> = journals
        .iter()
        .filter(|v| state.show_voided || v.status == VoucherStatus::Posted)
        .filter(|v| {
            if q.is_empty() {
                return true;
            }
            v.display_number().to_lowercase().contains(&q)
                || v.narration.to_lowercase().contains(&q)
                || v.notes.to_lowercase().contains(&q)
                || v.reference_no
                    .as_deref()
                    .unwrap_or("")
                    .to_lowercase()
                    .contains(&q)
        })
        .collect();

    egui::Frame::new()
        .fill(p.bg_card)
        .stroke(egui::Stroke::new(1.0, p.border))
        .corner_radius(egui::CornerRadius::same(8))
        .inner_margin(egui::Margin::same(10))
        .show(ui, |ui| {
            if rows.is_empty() {
                ui.add_space(24.0);
                ui.vertical_centered(|ui| {
                    ui.label(
                        RichText::new("No journal vouchers found in this date range.")
                            .color(p.text_muted),
                    );
                });
                ui.add_space(24.0);
                return;
            }

            TableBuilder::new(ui)
                .id_salt("journals_table")
                .striped(true)
                .resizable(true)
                .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                .column(Column::initial(84.0).at_least(76.0)) // Date
                .column(Column::initial(82.0).at_least(72.0)) // Voucher #
                .column(Column::initial(70.0).at_least(56.0)) // Lines
                .column(Column::remainder().at_least(180.0)) // Narration & Notes
                .column(Column::initial(104.0).at_least(86.0)) // Total
                .column(Column::initial(155.0).at_least(138.0)) // Actions
                .header(24.0, |mut header| {
                    for lbl in [
                        "Date",
                        "No.",
                        "Lines",
                        "Narration / Notes",
                        "Total (₹)",
                        "Actions",
                    ] {
                        header.col(|ui| {
                            ui.label(RichText::new(lbl).strong().size(11.5));
                        });
                    }
                })
                .body(|mut body| {
                    for v in rows {
                        let voided = v.status == VoucherStatus::Voided;
                        body.row(30.0, |mut r| {
                            r.col(|ui| {
                                let rt =
                                    RichText::new(v.voucher_date.format("%d-%m-%Y").to_string())
                                        .size(11.5);
                                ui.label(if voided {
                                    rt.color(p.text_muted).strikethrough()
                                } else {
                                    rt
                                });
                            });
                            r.col(|ui| {
                                let rt = RichText::new(v.display_number()).monospace().size(11.5);
                                ui.label(if voided {
                                    rt.color(p.text_muted).strikethrough()
                                } else {
                                    rt
                                });
                            });
                            r.col(|ui| {
                                ui.label(
                                    RichText::new(format!("{} lines", v.entries.len()))
                                        .size(11.5)
                                        .color(p.text_muted),
                                );
                            });
                            r.col(|ui| {
                                let mut txt = v.narration.clone();
                                if !v.notes.trim().is_empty() {
                                    txt.push_str(&format!("  |  Note: {}", v.notes.trim()));
                                }
                                if voided {
                                    txt = format!("[VOIDED] {txt}");
                                }
                                ui.label(RichText::new(txt).size(11.5).color(p.text_muted));
                            });
                            r.col(|ui| {
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        let rt = RichText::new(format_inr_plain(v.amount))
                                            .monospace()
                                            .strong()
                                            .color(if voided { p.text_muted } else { p.accent });
                                        ui.label(if voided { rt.strikethrough() } else { rt });
                                    },
                                );
                            });
                            r.col(|ui| {
                                ui.horizontal(|ui| {
                                    let is_open = state.expanded_id == Some(v.id);
                                    if ui
                                        .small_button(if is_open { "Hide" } else { "Lines" })
                                        .clicked()
                                    {
                                        state.expanded_id = if is_open { None } else { Some(v.id) };
                                    }
                                    if ui
                                        .small_button("Save")
                                        .on_hover_text("Save PDF")
                                        .clicked()
                                    {
                                        action = JournalAction::SaveVoucherPdf(v.clone());
                                    }
                                    if ui
                                        .small_button("Print")
                                        .on_hover_text("Print half-A4 (A5) across pages")
                                        .clicked()
                                    {
                                        action = JournalAction::PrintVoucherPdf(v.clone());
                                    }
                                    if can_write && !voided && ui.small_button("Void").clicked() {
                                        state.void_target = Some(v.clone());
                                        state.void_reason.clear();
                                    }
                                });
                            });
                        });
                    }
                });

            // Expanded lines detail panel below the table
            if let Some(exp_id) = state.expanded_id
                && let Some(v) = journals.iter().find(|v| v.id == exp_id)
            {
                ui.add_space(10.0);
                ui.separator();
                ui.add_space(6.0);
                ui.label(
                    RichText::new(format!("Lines for {} — {}", v.display_number(), v.narration))
                        .strong()
                        .size(12.5),
                );
                if !v.notes.trim().is_empty() {
                    ui.label(
                        RichText::new(format!("Notes: {}", v.notes.trim()))
                            .size(11.5)
                            .color(p.text_muted),
                    );
                }
                ui.add_space(4.0);
                egui::Grid::new("expanded_journal_lines")
                    .num_columns(5)
                    .spacing([12.0, 4.0])
                    .show(ui, |ui| {
                        for h in ["Account", "Party", "Memo", "Debit (₹)", "Credit (₹)"] {
                            ui.label(RichText::new(h).strong().size(11.0).color(p.text_muted));
                        }
                        ui.end_row();
                        for e in &v.entries {
                            let acc_name = accounts
                                .iter()
                                .find(|a| a.id == e.account_id)
                                .map(|a| format!("{} — {}", a.code, a.name))
                                .unwrap_or_else(|| "Account".into());
                            let pt_name = e
                                .party_id
                                .and_then(|pid| parties.iter().find(|pt| pt.id == pid))
                                .map(|pt| pt.name.as_str())
                                .unwrap_or("-");
                            ui.label(RichText::new(acc_name).size(11.5));
                            ui.label(RichText::new(pt_name).size(11.5).color(p.text_muted));
                            ui.label(
                                RichText::new(e.memo.as_deref().unwrap_or("-"))
                                    .size(11.5)
                                    .color(p.text_muted),
                            );
                            ui.label(
                                RichText::new(if e.debit > Decimal::ZERO {
                                    format_inr_plain(e.debit)
                                } else {
                                    "-".into()
                                })
                                .monospace()
                                .size(11.5),
                            );
                            ui.label(
                                RichText::new(if e.credit > Decimal::ZERO {
                                    format_inr_plain(e.credit)
                                } else {
                                    "-".into()
                                })
                                .monospace()
                                .size(11.5),
                            );
                            ui.end_row();
                        }
                    });
            }
        });

    // Void Modal
    if let Some(target) = state.void_target.clone() {
        let mut open = true;
        egui::Window::new(format!("Void {}", target.display_number()))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show(ui.ctx(), |ui| {
                ui.label(format!(
                    "Voiding {} ({}) reverses all debit and credit lines.",
                    target.display_number(),
                    format_inr(target.amount)
                ));
                ui.add_space(6.0);
                ui.label("Reason *");
                ui.add(
                    egui::TextEdit::singleline(&mut state.void_reason)
                        .desired_width(300.0)
                        .hint_text("e.g. Incorrect adjustment"),
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(crate::theme::filled_button("Confirm Void", p.outflow))
                        .clicked()
                    {
                        let reason = state.void_reason.trim();
                        if !reason.is_empty() {
                            action = JournalAction::VoidVoucher {
                                voucher_id: target.id,
                                reason: reason.to_string(),
                            };
                            state.void_target = None;
                        }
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

fn build_manual_journal_request(
    state: &JournalState,
    operator_name: &str,
    workstation: &str,
) -> Result<ManualJournalRequest, String> {
    let voucher_date = NaiveDate::parse_from_str(state.entry_date_text.trim(), "%Y-%m-%d")
        .map_err(|_| "Enter a valid date in YYYY-MM-DD format.".to_string())?;
    let narration = state.narration.trim();
    if narration.is_empty() {
        return Err("Enter a narration for the journal voucher.".into());
    }

    let mut lines = Vec::new();
    for (idx, line) in state.lines.iter().enumerate() {
        let dr = parse_dec(&line.debit_text);
        let cr = parse_dec(&line.credit_text);
        if dr == Decimal::ZERO && cr == Decimal::ZERO && line.account_id.is_none() {
            continue;
        }
        let account_id = line
            .account_id
            .ok_or_else(|| format!("Line {}: select an account.", idx + 1))?;
        if dr < Decimal::ZERO || cr < Decimal::ZERO {
            return Err(format!("Line {}: amounts cannot be negative.", idx + 1));
        }
        if dr > Decimal::ZERO && cr > Decimal::ZERO {
            return Err(format!(
                "Line {}: enter either Debit or Credit, not both.",
                idx + 1
            ));
        }
        if dr == Decimal::ZERO && cr == Decimal::ZERO {
            return Err(format!("Line {}: enter a Debit or Credit amount.", idx + 1));
        }
        let memo = {
            let m = line.memo.trim();
            if m.is_empty() { None } else { Some(m.to_string()) }
        };
        lines.push(JournalLineRequest {
            account_id,
            party_id: line.party_id,
            debit: dr,
            credit: cr,
            memo,
        });
    }

    let reference_no = {
        let r = state.reference_no.trim();
        if r.is_empty() { None } else { Some(r.to_string()) }
    };

    Ok(ManualJournalRequest {
        voucher_date,
        narration: narration.to_string(),
        notes: state.notes.trim().to_string(),
        reference_no,
        lines,
        created_by: operator_name.to_string(),
        workstation: Some(workstation.to_string()),
    })
}

fn show_bank_reconciliation(
    ui: &mut egui::Ui,
    accounts: &[Account],
    bank_vouchers: &[Voucher],
    state: &mut JournalState,
    p: Palette,
) {
    let bank_accounts: Vec<&Account> = accounts
        .iter()
        .filter(|a| {
            a.is_active
                && matches!(
                    a.subtype,
                    counts_core::AccountSubtype::Bank | counts_core::AccountSubtype::Upi
                )
        })
        .collect();

    if state.bank_account_id.is_none()
        && let Some(first) = bank_accounts.first()
    {
        state.bank_account_id = Some(first.id);
    }

    egui::Frame::new()
        .fill(p.bg_subtle)
        .stroke(egui::Stroke::new(1.0, p.border))
        .corner_radius(egui::CornerRadius::same(6))
        .inner_margin(egui::Margin::same(12))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Bank / UPI Account:").strong());
                let sel_name = state
                    .bank_account_id
                    .and_then(|id| bank_accounts.iter().find(|a| a.id == id))
                    .map(|a| format!("{} ({})", a.name, a.code))
                    .unwrap_or_else(|| "Select account...".into());
                egui::ComboBox::from_id_salt("bank_rec_acc_cb")
                    .selected_text(sel_name)
                    .width(220.0)
                    .show_ui(ui, |ui| {
                        for a in &bank_accounts {
                            ui.selectable_value(
                                &mut state.bank_account_id,
                                Some(a.id),
                                format!("{} ({})", a.name, a.code),
                            );
                        }
                    });
                if ui
                    .add(crate::theme::primary_button("Import Bank CSV…", p))
                    .on_hover_text("CSV with Date, Narration/Description, Ref/UTR, Debit, Credit")
                    .clicked()
                    && let Some(path) = rfd::FileDialog::new()
                        .add_filter("CSV File", &["csv"])
                        .pick_file()
                {
                    match std::fs::read_to_string(&path) {
                        Ok(txt) => match counts_core::parse_bank_statement_csv(&txt) {
                            Ok(rows) => {
                                state.bank_rows = rows;
                                state.bank_error = None;
                            }
                            Err(e) => state.bank_error = Some(e),
                        },
                        Err(e) => state.bank_error = Some(format!("Could not read file: {e}")),
                    }
                }
                if !state.bank_rows.is_empty() && ui.button("Clear CSV").clicked() {
                    state.bank_rows.clear();
                    state.bank_error = None;
                }
            });
            if let Some(ref err) = state.bank_error {
                ui.add_space(4.0);
                ui.label(RichText::new(err).color(p.outflow).size(12.0));
            }
        });

    ui.add_space(8.0);
    if state.bank_rows.is_empty() {
        ui.label(
            RichText::new("Import a bank/UPI CSV statement above to auto-match against Receipts & Payments.")
                .color(p.text_muted),
        );
        return;
    }

    let Some(bank_acc_id) = state.bank_account_id else {
        ui.label(RichText::new("Select a Bank/UPI account.").color(p.outflow));
        return;
    };

    let rep = counts_core::reconcile_bank_statement(&state.bank_rows, bank_vouchers, bank_acc_id);
    ui.columns(3, |cols| {
        crate::widgets::kpi_card(
            &mut cols[0],
            "Matched",
            &rep.matched.len().to_string(),
            "Bank rows matched to vouchers",
            p.inflow,
            p,
        );
        crate::widgets::kpi_card(
            &mut cols[1],
            "Unmatched in Bank",
            &rep.unmatched_bank.len().to_string(),
            "Missing in Counts books",
            if rep.unmatched_bank.is_empty() {
                p.text_primary
            } else {
                p.outflow
            },
            p,
        );
        crate::widgets::kpi_card(
            &mut cols[2],
            "Uncleared in Books",
            &rep.unmatched_books.len().to_string(),
            "Vouchers not in CSV",
            p.udhaar,
            p,
        );
    });

    ui.add_space(8.0);
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if !rep.unmatched_bank.is_empty() {
                ui.label(
                    RichText::new("Unmatched Bank Entries (Not yet recorded in Counts)")
                        .strong()
                        .color(p.outflow),
                );
                ui.add_space(4.0);
                for r in &rep.unmatched_bank {
                    ui.horizontal(|ui| {
                        ui.label(r.date.format("%d-%m-%Y").to_string());
                        ui.label(RichText::new(&r.description).strong());
                        if !r.reference.is_empty() {
                            ui.label(RichText::new(format!("[{}]", r.reference)).color(p.text_muted));
                        }
                        if r.credit > Decimal::ZERO {
                            ui.label(
                                RichText::new(format!("+{} (Cr)", format_inr(r.credit)))
                                    .color(p.inflow)
                                    .strong(),
                            );
                        } else {
                            ui.label(
                                RichText::new(format!("-{} (Dr)", format_inr(r.debit)))
                                    .color(p.outflow)
                                    .strong(),
                            );
                        }
                    });
                }
                ui.add_space(10.0);
            }

            if !rep.unmatched_books.is_empty() {
                ui.label(
                    RichText::new("Uncleared Book Vouchers (Not in imported bank CSV)")
                        .strong()
                        .color(p.udhaar),
                );
                ui.add_space(4.0);
                for v in &rep.unmatched_books {
                    ui.horizontal(|ui| {
                        ui.label(v.voucher_date.format("%d-%m-%Y").to_string());
                        ui.label(RichText::new(v.display_number()).strong());
                        ui.label(&v.narration);
                        ui.label(format_inr(v.amount));
                    });
                }
                ui.add_space(10.0);
            }

            if !rep.matched.is_empty() {
                ui.label(RichText::new("Matched Entries").strong().color(p.inflow));
                ui.add_space(4.0);
                for (r, v) in &rep.matched {
                    ui.horizontal(|ui| {
                        ui.label(r.date.format("%d-%m-%Y").to_string());
                        ui.label(format_inr(r.net_amount()));
                        ui.label("↔");
                        ui.label(RichText::new(v.display_number()).strong());
                        ui.label(RichText::new(&r.description).color(p.text_muted));
                    });
                }
            }
        });
}
