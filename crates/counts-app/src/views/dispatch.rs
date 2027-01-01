use crate::theme::{Palette, bold_text, filled_button, primary_button, semibold_text};
use crate::widgets::searchable_party_picker;
use chrono::{Duration, NaiveDate};
use counts_core::{
    Dispatch, DispatchStatus, NewDispatchRequest, Party, PaymentMode, Trade, TradeStatus,
    format_inr, matches_query, parse_amount, summarize_dispatches,
};
use counts_print::PageSize;
use eframe::egui::{self, Color32, CornerRadius, RichText, Stroke};
use egui_extras::{Column, TableBuilder};
use rust_decimal::Decimal;
use std::str::FromStr;
use uuid::Uuid;

pub enum DispatchAction {
    None,
    Refresh,
    Post(NewDispatchRequest),
    UpdateStatus {
        dispatch_id: Uuid,
        status: DispatchStatus,
    },
    Void {
        dispatch_id: Uuid,
        reason: String,
    },
    ExportPdf {
        dispatch: Dispatch,
        size: PageSize,
    },
    PrintThermal(Dispatch),
    ExportCsv(Vec<Dispatch>),
}

pub struct DispatchState {
    pub from_date: NaiveDate,
    pub to_date: NaiveDate,
    pub search: String,
    pub status_filter: Option<DispatchStatus>,
    pub show_voided: bool,

    // Form state
    pub dispatch_date_text: String,
    pub vehicle_no: String,
    pub transporter_id: Option<Uuid>,
    pub driver_name: String,
    pub driver_phone: String,
    pub origin: String,
    pub destination: String,
    pub linked_trade_id: Option<Uuid>,
    pub pkgs_text: String,
    pub weight_text: String,
    pub freight_text: String,
    pub hamali_text: String,
    pub advance_text: String,
    pub payment_mode: PaymentMode,
    pub post_to_ledger: bool,
    pub notes: String,
    pub form_error: Option<String>,

    // Void modal
    pub void_target: Option<Dispatch>,
    pub void_reason: String,
}

impl DispatchState {
    pub fn new(today: NaiveDate) -> Self {
        Self {
            from_date: today - Duration::days(30),
            to_date: today,
            search: String::new(),
            status_filter: None,
            show_voided: true,
            dispatch_date_text: today.format("%Y-%m-%d").to_string(),
            vehicle_no: String::new(),
            transporter_id: None,
            driver_name: String::new(),
            driver_phone: String::new(),
            origin: String::new(),
            destination: String::new(),
            linked_trade_id: None,
            pkgs_text: String::new(),
            weight_text: String::new(),
            freight_text: String::new(),
            hamali_text: String::new(),
            advance_text: String::new(),
            payment_mode: PaymentMode::Cash,
            post_to_ledger: true,
            notes: String::new(),
            form_error: None,
            void_target: None,
            void_reason: String::new(),
        }
    }

    pub fn clear_form(&mut self, today: NaiveDate) {
        self.dispatch_date_text = today.format("%Y-%m-%d").to_string();
        self.vehicle_no.clear();
        self.driver_name.clear();
        self.driver_phone.clear();
        self.linked_trade_id = None;
        self.pkgs_text.clear();
        self.weight_text.clear();
        self.freight_text.clear();
        self.hamali_text.clear();
        self.advance_text.clear();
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
    dispatches: &[Dispatch],
    state: &mut DispatchState,
    operator_name: &str,
    workstation: &str,
    can_write: bool,
    p: Palette,
) -> DispatchAction {
    if !can_write {
        state.void_target = None;
    }
    let mut action = DispatchAction::None;

    // Header
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(bold_text("Transporter & Vehicle Dispatch", 22.0, p.text_primary));
            ui.label(
                RichText::new(
                    "Track LR / bilty dispatches, vehicle numbers, freight charges, advances, and gate-pass thermal slips.",
                )
                .size(12.5)
                .color(p.text_muted),
            );
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("Export CSV").clicked() {
                let q = state.search.trim();
                let ql = q.to_lowercase();
                let exported: Vec<Dispatch> = dispatches
                    .iter()
                    .filter(|d| state.show_voided || d.status != DispatchStatus::Voided)
                    .filter(|d| state.status_filter.is_none_or(|f| d.status == f))
                    .filter(|d| {
                        if q.is_empty() {
                            return true;
                        }
                        let t_name = d.transporter_name.as_deref().unwrap_or("");
                        let t_code = d
                            .transporter_party_id
                            .and_then(|id| parties.iter().find(|pt| pt.id == id))
                            .and_then(|pt| pt.code.as_deref());
                        matches_query(q, t_name, t_code)
                            || d.display_number().to_lowercase().contains(&ql)
                            || d.vehicle_no.to_lowercase().contains(&ql)
                            || d.driver_name.to_lowercase().contains(&ql)
                            || d.origin.to_lowercase().contains(&ql)
                            || d.destination.to_lowercase().contains(&ql)
                    })
                    .cloned()
                    .collect();
                action = DispatchAction::ExportCsv(exported);
            }
            if ui.button("Refresh").clicked() {
                action = DispatchAction::Refresh;
            }
            for (label, days) in [("Today", 0), ("7 Days", 7), ("30 Days", 30), ("90 Days", 90)] {
                let target_from = today - Duration::days(days);
                let active = state.from_date == target_from && state.to_date == today;
                if ui.selectable_label(active, label).clicked() {
                    state.from_date = target_from;
                    state.to_date = today;
                    action = DispatchAction::Refresh;
                }
            }
        });
    });

    ui.add_space(10.0);

    // KPI strip
    let sum = summarize_dispatches(dispatches);
    ui.columns(4, |cols| {
        kpi_card(
            &mut cols[0],
            "Active Trips / Dispatches",
            &sum.total_dispatches.to_string(),
            &format!("{} in transit  •  {} delivered", sum.in_transit_count, sum.delivered_count),
            p.accent,
            p,
        );
        kpi_card(
            &mut cols[1],
            "Load Moved",
            &format!("{} pkgs", sum.total_pkgs),
            &format!("{} kg total", sum.total_weight_kg.normalize()),
            p.text_primary,
            p,
        );
        kpi_card(
            &mut cols[2],
            "Freight + Loading",
            &format_inr(sum.total_freight + sum.total_hamali),
            &format!("Advance paid: {}", format_inr(sum.total_advance_paid)),
            p.udhaar,
            p,
        );
        kpi_card(
            &mut cols[3],
            "Balance Payable",
            &format_inr(sum.total_balance_payable),
            "Pending transporter settlement",
            if sum.total_balance_payable > Decimal::ZERO {
                p.outflow
            } else {
                p.inflow
            },
            p,
        );
    });

    ui.add_space(12.0);

    // Entry card
    if can_write {
        egui::Frame::new()
            .fill(p.bg_card)
            .stroke(Stroke::new(1.0, p.border))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(egui::Margin::same(14))
            .show(ui, |ui| {
                ui.label(semibold_text("New Vehicle Dispatch (LR / Bilty)", 14.5, p.text_primary));
                ui.add_space(8.0);

                // Row 1: Vehicle, Transporter, Driver, Phone, Date
                ui.horizontal_wrapped(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Vehicle No. *").size(11.5).color(p.text_muted));
                        ui.add_sized(
                            [135.0, 26.0],
                            egui::TextEdit::singleline(&mut state.vehicle_no)
                                .hint_text("MH-15-AB-1234"),
                        );
                    });

                    ui.vertical(|ui| {
                        ui.label(RichText::new("Transporter (code/name)").size(11.5).color(p.text_muted));
                        searchable_party_picker(
                            ui,
                            "dispatch_transporter",
                            &mut state.transporter_id,
                            parties,
                            true,
                            "Walk-in / Self",
                            220.0,
                            p,
                        );
                    });

                    ui.vertical(|ui| {
                        ui.label(RichText::new("Driver Name").size(11.5).color(p.text_muted));
                        ui.add_sized(
                            [135.0, 26.0],
                            egui::TextEdit::singleline(&mut state.driver_name).hint_text("Optional"),
                        );
                    });

                    ui.vertical(|ui| {
                        ui.label(RichText::new("Driver Phone").size(11.5).color(p.text_muted));
                        ui.add_sized(
                            [118.0, 26.0],
                            egui::TextEdit::singleline(&mut state.driver_phone).hint_text("10 digits"),
                        );
                    });

                    ui.vertical(|ui| {
                        ui.label(RichText::new("Date (YYYY-MM-DD)").size(11.5).color(p.text_muted));
                        ui.add_sized(
                            [110.0, 26.0],
                            egui::TextEdit::singleline(&mut state.dispatch_date_text),
                        );
                    });
                });

                ui.add_space(6.0);

                // Row 2: Origin, Destination, Linked Bill, Pkgs, Weight
                ui.horizontal_wrapped(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Origin / From").size(11.5).color(p.text_muted));
                        ui.add_sized(
                            [130.0, 26.0],
                            egui::TextEdit::singleline(&mut state.origin).hint_text("e.g. Nashik"),
                        );
                    });

                    ui.vertical(|ui| {
                        ui.label(RichText::new("Destination / To").size(11.5).color(p.text_muted));
                        ui.add_sized(
                            [135.0, 26.0],
                            egui::TextEdit::singleline(&mut state.destination).hint_text("e.g. Mumbai"),
                        );
                    });

                    ui.vertical(|ui| {
                        ui.label(RichText::new("Linked Bill (optional)").size(11.5).color(p.text_muted));
                        let posted_trades: Vec<&Trade> = recent_trades
                            .iter()
                            .filter(|t| t.status == TradeStatus::Posted)
                            .collect();
                        let sel_bill = state
                            .linked_trade_id
                            .and_then(|id| posted_trades.iter().find(|t| t.id == id))
                            .map(|t| format!("{} · {}", t.display_number(), t.trade_date.format("%d-%m")))
                            .unwrap_or_else(|| "None".to_string());
                        egui::ComboBox::from_id_salt("dispatch_bill_link")
                            .width(175.0)
                            .selected_text(sel_bill)
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut state.linked_trade_id, None, "None");
                                for t in posted_trades.iter().take(60) {
                                    ui.selectable_value(
                                        &mut state.linked_trade_id,
                                        Some(t.id),
                                        format!(
                                            "{} · {} ({})",
                                            t.display_number(),
                                            t.trade_date.format("%d-%m"),
                                            format_inr(t.net_amount)
                                        ),
                                    );
                                }
                            });
                    });

                    ui.vertical(|ui| {
                        ui.label(RichText::new("Packages").size(11.5).color(p.text_muted));
                        ui.add_sized(
                            [80.0, 26.0],
                            egui::TextEdit::singleline(&mut state.pkgs_text).hint_text("0"),
                        );
                    });

                    ui.vertical(|ui| {
                        ui.label(RichText::new("Weight (kg)").size(11.5).color(p.text_muted));
                        ui.add_sized(
                            [95.0, 26.0],
                            egui::TextEdit::singleline(&mut state.weight_text).hint_text("0"),
                        );
                    });
                });

                ui.add_space(6.0);

                // Row 3: Freight, Loading, Advance, Mode, Notes, Submit
                ui.horizontal_wrapped(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Freight (₹)").size(11.5).color(p.text_muted));
                        ui.add_sized(
                            [105.0, 26.0],
                            egui::TextEdit::singleline(&mut state.freight_text).hint_text("0.00"),
                        );
                    });

                    ui.vertical(|ui| {
                        ui.label(RichText::new("Loading (₹)").size(11.5).color(p.text_muted));
                        ui.add_sized(
                            [95.0, 26.0],
                            egui::TextEdit::singleline(&mut state.hamali_text).hint_text("0.00"),
                        );
                    });

                    ui.vertical(|ui| {
                        ui.label(RichText::new("Advance Paid (₹)").size(11.5).color(p.text_muted));
                        ui.add_sized(
                            [112.0, 26.0],
                            egui::TextEdit::singleline(&mut state.advance_text).hint_text("0.00"),
                        );
                    });

                    ui.vertical(|ui| {
                        ui.label(RichText::new("Adv. Mode").size(11.5).color(p.text_muted));
                        egui::ComboBox::from_id_salt("dispatch_pay_mode")
                            .width(105.0)
                            .selected_text(state.payment_mode.label())
                            .show_ui(ui, |ui| {
                                for m in [
                                    PaymentMode::Cash,
                                    PaymentMode::Upi,
                                    PaymentMode::BankTransfer,
                                    PaymentMode::Cheque,
                                ] {
                                    ui.selectable_value(&mut state.payment_mode, m, m.label());
                                }
                            });
                    });

                    ui.vertical(|ui| {
                        ui.label(RichText::new("Notes").size(11.5).color(p.text_muted));
                        ui.add_sized(
                            [180.0, 26.0],
                            egui::TextEdit::singleline(&mut state.notes).hint_text("Load / seal remarks"),
                        );
                    });

                    ui.vertical(|ui| {
                        ui.label(RichText::new(" ").size(11.5));
                        if ui.add_sized([155.0, 28.0], primary_button("Save Dispatch (LR)", p)).clicked()
                        {
                            let vno = state.vehicle_no.trim();
                            let d_res = NaiveDate::parse_from_str(
                                state.dispatch_date_text.trim(),
                                "%Y-%m-%d",
                            );
                            if vno.is_empty() {
                                state.form_error = Some("Vehicle number is required.".into());
                            } else if d_res.is_err() {
                                state.form_error = Some("Enter a valid date (YYYY-MM-DD).".into());
                            } else {
                                let d = d_res.unwrap();
                                let parsed = (|| -> Result<_, String> {
                                    let freight = parse_opt_decimal(&state.freight_text, "Freight")?;
                                    let hamali = parse_opt_decimal(&state.hamali_text, "Loading / hamali")?;
                                    let advance = parse_opt_decimal(&state.advance_text, "Advance paid")?;
                                    let weight = parse_opt_decimal(&state.weight_text, "Weight (kg)")?;
                                    let pkgs = parse_opt_pkgs(&state.pkgs_text)?;
                                    Ok((freight, hamali, advance, weight, pkgs))
                                })();
                                match parsed {
                                    Err(msg) => {
                                        state.form_error = Some(msg);
                                    }
                                    Ok((freight, hamali, advance, weight, pkgs)) => {
                                        let transporter_name = state
                                            .transporter_id
                                            .and_then(|id| parties.iter().find(|pt| pt.id == id))
                                            .map(|pt| pt.name.clone());
                                        let linked_bill_no = state.linked_trade_id.and_then(|tid| {
                                            recent_trades
                                                .iter()
                                                .find(|t| t.id == tid)
                                                .map(Trade::display_number)
                                        });
                                        state.form_error = None;
                                        action = DispatchAction::Post(NewDispatchRequest {
                                            dispatch_date: d,
                                            vehicle_no: vno.to_uppercase(),
                                            transporter_party_id: state.transporter_id,
                                            transporter_name,
                                            driver_name: state.driver_name.trim().to_string(),
                                            driver_phone: state.driver_phone.trim().to_string(),
                                            origin: state.origin.trim().to_string(),
                                            destination: state.destination.trim().to_string(),
                                            linked_trade_id: state.linked_trade_id,
                                            linked_bill_no,
                                            pkgs_count: pkgs,
                                            weight_kg: weight,
                                            freight_amount: freight,
                                            hamali_amount: hamali,
                                            advance_paid: advance,
                                            payment_mode: state.payment_mode,
                                            post_to_ledger: state.post_to_ledger,
                                            notes: state.notes.trim().to_string(),
                                            created_by: operator_name.to_string(),
                                            workstation: Some(workstation.to_string()),
                                        });
                                    }
                                }
                            }
                        }
                    });
                });

                ui.add_space(4.0);
                ui.checkbox(
                    &mut state.post_to_ledger,
                    "Post freight, loading & advance to accounting ledger (Dr Freight/Loading, Cr Cash/Transporter)",
                );

                if let Some(ref err) = state.form_error {
                    ui.add_space(4.0);
                    ui.label(RichText::new(err).size(12.0).color(p.outflow));
                }
            });

        ui.add_space(12.0);
    }

    // Filter bar
    ui.horizontal(|ui| {
        ui.add_sized(
            [270.0, 26.0],
            egui::TextEdit::singleline(&mut state.search)
                .hint_text("Search LR #, vehicle, transporter, driver, route..."),
        );
        ui.selectable_value(&mut state.status_filter, None, "All");
        for st in DispatchStatus::ACTIVE_STATES {
            ui.selectable_value(&mut state.status_filter, Some(st), st.label());
        }
        ui.checkbox(&mut state.show_voided, "Show voided");
    });

    ui.add_space(6.0);

    let q = state.search.trim();
    let ql = q.to_lowercase();
    let filtered: Vec<&Dispatch> = dispatches
        .iter()
        .filter(|d| state.show_voided || d.status != DispatchStatus::Voided)
        .filter(|d| state.status_filter.is_none_or(|f| d.status == f))
        .filter(|d| {
            if q.is_empty() {
                return true;
            }
            let t_name = d.transporter_name.as_deref().unwrap_or("");
            let t_code = d
                .transporter_party_id
                .and_then(|id| parties.iter().find(|pt| pt.id == id))
                .and_then(|pt| pt.code.as_deref());
            matches_query(q, t_name, t_code)
                || d.display_number().to_lowercase().contains(&ql)
                || d.vehicle_no.to_lowercase().contains(&ql)
                || d.driver_name.to_lowercase().contains(&ql)
                || d.origin.to_lowercase().contains(&ql)
                || d.destination.to_lowercase().contains(&ql)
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
                .column(Column::exact(84.0)) // LR #
                .column(Column::exact(78.0)) // Date
                .column(Column::exact(106.0)) // Vehicle
                .column(Column::remainder().at_least(120.0)) // Transporter / Driver
                .column(Column::exact(132.0)) // Route
                .column(Column::exact(74.0)) // Load
                .column(Column::exact(92.0)) // Balance
                .column(Column::exact(98.0)) // Status
                .column(Column::exact(175.0)) // Actions
                .header(26.0, |mut header| {
                    for lbl in [
                        "LR #",
                        "Date",
                        "Vehicle",
                        "Transporter / Driver",
                        "Route",
                        "Load",
                        "Balance",
                        "Status",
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
                                    RichText::new("No vehicle dispatches in this period.")
                                        .size(12.5)
                                        .color(p.text_muted),
                                );
                            });
                            for _ in 0..8 {
                                row.col(|_| {});
                            }
                        });
                    }
                    for d in filtered {
                        let voided = d.status == DispatchStatus::Voided;
                        let col = if voided { p.text_muted } else { p.text_primary };
                        body.row(32.0, |mut row| {
                            row.col(|ui| {
                                let mut rt = RichText::new(d.display_number()).monospace().color(col);
                                if voided {
                                    rt = rt.strikethrough();
                                }
                                ui.label(rt);
                            });
                            row.col(|ui| {
                                ui.label(
                                    RichText::new(d.dispatch_date.format("%d-%m-%y").to_string())
                                        .size(11.5)
                                        .color(col),
                                );
                            });
                            row.col(|ui| {
                                ui.label(
                                    RichText::new(&d.vehicle_no)
                                        .monospace()
                                        .strong()
                                        .size(11.5)
                                        .color(col),
                                );
                            });
                            row.col(|ui| {
                                let t_lbl = d.transporter_name.as_deref().unwrap_or("Self / Walk-in");
                                let drv = if d.driver_name.is_empty() {
                                    String::new()
                                } else {
                                    format!(" · {}", d.driver_name)
                                };
                                ui.label(
                                    RichText::new(format!("{t_lbl}{drv}")).size(11.5).color(col),
                                );
                            });
                            row.col(|ui| {
                                ui.label(
                                    RichText::new(format!(
                                        "{} → {}",
                                        if d.origin.is_empty() { "-" } else { &d.origin },
                                        if d.destination.is_empty() { "-" } else { &d.destination }
                                    ))
                                    .size(11.5)
                                    .color(col),
                                );
                            });
                            row.col(|ui| {
                                ui.label(
                                    RichText::new(format!("{} / {}kg", d.pkgs_count, d.weight_kg.normalize()))
                                        .size(11.0)
                                        .color(p.text_muted),
                                );
                            });
                            row.col(|ui| {
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        let bal = d.balance_payable();
                                        ui.label(
                                            RichText::new(format_inr(bal)).size(11.5).color(
                                                if voided {
                                                    p.text_muted
                                                } else if bal > Decimal::ZERO {
                                                    p.outflow
                                                } else {
                                                    p.inflow
                                                },
                                            ),
                                        );
                                    },
                                );
                            });
                            row.col(|ui| {
                                if can_write && !voided {
                                    let mut cur = d.status;
                                    egui::ComboBox::from_id_salt(("disp_st", d.id))
                                        .width(90.0)
                                        .selected_text(cur.label())
                                        .show_ui(ui, |ui| {
                                            for st in DispatchStatus::ACTIVE_STATES {
                                                if ui
                                                    .selectable_value(&mut cur, st, st.label())
                                                    .changed()
                                                {
                                                    action = DispatchAction::UpdateStatus {
                                                        dispatch_id: d.id,
                                                        status: cur,
                                                    };
                                                }
                                            }
                                        });
                                } else {
                                    let sc = match d.status {
                                        DispatchStatus::Delivered => p.inflow,
                                        DispatchStatus::InTransit => p.udhaar,
                                        DispatchStatus::Dispatched => p.accent,
                                        DispatchStatus::Voided => p.text_muted,
                                    };
                                    ui.label(RichText::new(d.status.label()).size(11.5).color(sc));
                                }
                            });
                            row.col(|ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
                                    if ui.small_button("Thermal").clicked() {
                                        action = DispatchAction::PrintThermal(d.clone());
                                    }
                                    if ui.small_button("LR PDF").clicked() {
                                        action = DispatchAction::ExportPdf {
                                            dispatch: d.clone(),
                                            size: PageSize::A5,
                                        };
                                    }
                                    if can_write && !voided && ui.small_button("Void").clicked() {
                                        state.void_target = Some(d.clone());
                                        state.void_reason.clear();
                                    }
                                });
                            });
                        });
                    }
                });
        });

    // Void confirmation modal
    if let Some(target) = state.void_target.clone() {
        let mut keep_open = true;
        egui::Window::new(format!("Void {}", target.display_number()))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .open(&mut keep_open)
            .show(ui.ctx(), |ui| {
                ui.label(format!(
                    "Void dispatch {} (Vehicle {})? Any linked freight ledger entry will be reversed.",
                    target.display_number(),
                    target.vehicle_no
                ));
                ui.add_space(6.0);
                ui.add_sized(
                    [320.0, 26.0],
                    egui::TextEdit::singleline(&mut state.void_reason)
                        .hint_text("Reason for voiding..."),
                );
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui.add(filled_button("Confirm Void", p.outflow)).clicked() {
                        action = DispatchAction::Void {
                            dispatch_id: target.id,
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

fn parse_opt_decimal(raw: &str, label: &str) -> Result<Decimal, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(Decimal::ZERO);
    }
    let val = parse_amount(trimmed)
        .ok()
        .or_else(|| Decimal::from_str(trimmed).ok())
        .ok_or_else(|| format!("{label} must be a valid number."))?;
    if val < Decimal::ZERO {
        return Err(format!("{label} cannot be negative."));
    }
    Ok(val)
}

fn parse_opt_pkgs(raw: &str) -> Result<i32, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(0);
    }
    let val = trimmed
        .parse::<i32>()
        .map_err(|_| "Packages / crates must be a whole number.".to_string())?;
    if val < 0 {
        return Err("Packages / crates cannot be negative.".into());
    }
    Ok(val)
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
