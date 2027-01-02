use crate::theme::Palette;
use crate::widgets::{kpi_card, searchable_party_picker};
use chrono::{Local, NaiveDate};
use counts_core::{
    Commodity, NewStorageLotRequest, Party, StorageDispatchRequest, StorageLocation, StorageLot,
    StorageLotStatus, StorageMovement, format_inr, matches_query, parse_amount, summarize_storage,
};
use eframe::egui::{self, RichText};
use egui_extras::{Column, TableBuilder};
use rust_decimal::Decimal;
use uuid::Uuid;

pub enum StorageAction {
    None,
    Refresh,
    CreateLot(NewStorageLotRequest),
    DispatchLot(StorageDispatchRequest),
    VoidLot(Uuid),
}

pub struct StorageState {
    pub search: String,
    pub location_filter: Option<StorageLocation>,
    pub show_cleared: bool,
    pub entry_open: bool,

    // Inward lot form
    pub lot_no: String,
    pub party_id: Option<Uuid>,
    pub commodity_name: String,
    pub location: StorageLocation,
    pub chamber: String,
    pub inward_date_text: String,
    pub qty_text: String,
    pub weight_text: String,
    pub rent_rate_text: String,
    pub notes: String,
    pub form_error: Option<String>,

    // Outward / Dispatch modal
    pub dispatch_target: Option<StorageLot>,
    pub out_date_text: String,
    pub out_qty_text: String,
    pub out_rent_text: String,
    pub out_notes: String,
    pub out_error: Option<String>,
}

impl StorageState {
    pub fn new(today: NaiveDate) -> Self {
        Self {
            search: String::new(),
            location_filter: None,
            show_cleared: false,
            entry_open: true,
            lot_no: String::new(),
            party_id: None,
            commodity_name: String::new(),
            location: StorageLocation::ColdStorage,
            chamber: String::new(),
            inward_date_text: today.format("%Y-%m-%d").to_string(),
            qty_text: String::new(),
            weight_text: "0".into(),
            rent_rate_text: "2.00".into(),
            notes: String::new(),
            form_error: None,
            dispatch_target: None,
            out_date_text: today.format("%Y-%m-%d").to_string(),
            out_qty_text: String::new(),
            out_rent_text: "0.00".into(),
            out_notes: String::new(),
            out_error: None,
        }
    }

    pub fn clear_form(&mut self) {
        self.lot_no.clear();
        self.commodity_name.clear();
        self.chamber.clear();
        self.qty_text.clear();
        self.weight_text = "0".into();
        self.notes.clear();
        self.form_error = None;
    }
}

#[allow(clippy::too_many_arguments)]
pub fn show(
    ui: &mut egui::Ui,
    today: NaiveDate,
    parties: &[Party],
    commodities: &[Commodity],
    lots: &[StorageLot],
    movements: &[StorageMovement],
    state: &mut StorageState,
    actor: &str,
    can_write: bool,
    p: Palette,
) -> StorageAction {
    let mut action = StorageAction::None;
    if !can_write {
        state.entry_open = false;
        state.dispatch_target = None;
    }

    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(RichText::new("Cold Store").size(22.0).strong());
            ui.label(
                RichText::new("Track cold storage chambers, godown lots, outward dispatches, and daily storage rent")
                    .size(12.0)
                    .color(p.text_muted),
            );
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("Refresh").clicked() {
                action = StorageAction::Refresh;
            }
            if can_write
                && ui
                    .add(crate::theme::primary_button(
                        if state.entry_open { "Hide Form" } else { "+ Inward Lot" },
                        p,
                    ))
                    .clicked()
            {
                state.entry_open = !state.entry_open;
            }
        });
    });

    ui.add_space(10.0);

    let sum = summarize_storage(lots, today);
    ui.columns(4, |cols| {
        kpi_card(
            &mut cols[0],
            "Active Lots",
            &sum.active_lots.to_string(),
            "In storage / partial",
            p.accent,
            p,
        );
        kpi_card(
            &mut cols[1],
            "Cold Storage",
            &format!("{} pkgs", sum.cold_storage_pkgs),
            "Chambers & cold rooms",
            p.inflow,
            p,
        );
        kpi_card(
            &mut cols[2],
            "Godown & Shop",
            &format!("{} pkgs", sum.godown_pkgs + sum.shop_floor_pkgs),
            &format!("Godown: {} | Floor: {}", sum.godown_pkgs, sum.shop_floor_pkgs),
            p.udhaar,
            p,
        );
        kpi_card(
            &mut cols[3],
            "Est. Accrued Rent",
            &format_inr(sum.est_accrued_rent),
            "On remaining packages",
            p.outflow,
            p,
        );
    });

    ui.add_space(10.0);

    if can_write && state.entry_open {
        egui::Frame::new()
            .fill(p.bg_subtle)
            .stroke(egui::Stroke::new(1.0, p.border))
            .corner_radius(egui::CornerRadius::same(6))
            .inner_margin(egui::Margin::same(12))
            .show(ui, |ui| {
                ui.label(RichText::new("New Storage Inward Lot").strong().size(13.5));
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label("Lot # *");
                    ui.add(
                        egui::TextEdit::singleline(&mut state.lot_no)
                            .desired_width(90.0)
                            .hint_text("CS-101"),
                    );
                    ui.label("Party *");
                    searchable_party_picker(
                        ui,
                        "storage_party_picker",
                        &mut state.party_id,
                        parties,
                        false,
                        "Select party...",
                        190.0,
                        p,
                    );
                    ui.label("Fruit *");
                    ui.add(
                        egui::TextEdit::singleline(&mut state.commodity_name)
                            .desired_width(140.0)
                            .hint_text("Shimla Apple"),
                    );
                    ui.label("Location");
                    egui::ComboBox::from_id_salt("storage_loc_cb")
                        .selected_text(state.location.label())
                        .width(115.0)
                        .show_ui(ui, |ui| {
                            for loc in StorageLocation::ALL {
                                ui.selectable_value(&mut state.location, loc, loc.label());
                            }
                        });
                });
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Quick fruit:").size(11.0).color(p.text_muted));
                    for c in commodities.iter().filter(|c| c.is_active) {
                        if ui.small_button(&c.name).clicked() {
                            state.commodity_name = c.name.clone();
                        }
                    }
                });
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label("Chamber/Rack");
                    ui.add(
                        egui::TextEdit::singleline(&mut state.chamber)
                            .desired_width(95.0)
                            .hint_text("Chamber-1"),
                    );
                    ui.label("Date *");
                    crate::theme::date_input_with_picker(
                        ui,
                        "storage_inward_date",
                        &mut state.inward_date_text,
                        90.0,
                    );
                    ui.label("Qty (Pkgs) *");
                    ui.add(egui::TextEdit::singleline(&mut state.qty_text).desired_width(65.0));
                    ui.label("Wt (kg)");
                    ui.add(egui::TextEdit::singleline(&mut state.weight_text).desired_width(70.0));
                    ui.label("Rent/Pkg/Day (Rs)");
                    ui.add(egui::TextEdit::singleline(&mut state.rent_rate_text).desired_width(65.0));
                    ui.label("Notes");
                    ui.add(egui::TextEdit::singleline(&mut state.notes).desired_width(140.0));

                    if ui
                        .add(crate::theme::primary_button("Save Lot", p))
                        .clicked()
                    {
                        let party_name = state
                            .party_id
                            .and_then(|pid| parties.iter().find(|pt| pt.id == pid))
                            .map(|pt| pt.name.clone())
                            .unwrap_or_else(|| "Self Stock".into());
                        let d_res = NaiveDate::parse_from_str(state.inward_date_text.trim(), "%Y-%m-%d");
                        let qty_res = state.qty_text.trim().parse::<i32>();
                        let wt_res = parse_amount(state.weight_text.trim());
                        let rent_res = parse_amount(state.rent_rate_text.trim());
                        match (d_res, qty_res, wt_res, rent_res) {
                            (Ok(inward_date), Ok(qty), Ok(weight_kg), Ok(rent)) if qty > 0 => {
                                action = StorageAction::CreateLot(NewStorageLotRequest {
                                    lot_no: state.lot_no.clone(),
                                    party_id: state.party_id,
                                    party_name,
                                    commodity_name: state.commodity_name.clone(),
                                    location: state.location,
                                    chamber: if state.chamber.trim().is_empty() {
                                        None
                                    } else {
                                        Some(state.chamber.clone())
                                    },
                                    inward_date,
                                    qty,
                                    weight_kg,
                                    rent_rate_per_pkg_day: rent,
                                    notes: state.notes.clone(),
                                    created_by: actor.to_string(),
                                });
                            }
                            _ => {
                                state.form_error = Some(
                                    "Enter valid Lot #, Fruit, YYYY-MM-DD date, positive Qty, and numbers."
                                        .into(),
                                );
                            }
                        }
                    }
                });
                if let Some(ref err) = state.form_error {
                    ui.add_space(4.0);
                    ui.label(RichText::new(err).color(p.outflow).size(11.5));
                }
            });
        ui.add_space(8.0);
    }

    // Filters
    ui.horizontal_wrapped(|ui| {
        ui.label("Search:");
        ui.add(
            egui::TextEdit::singleline(&mut state.search)
                .desired_width(210.0)
                .hint_text("Lot #, party, fruit, chamber..."),
        );
        if ui
            .selectable_label(state.location_filter.is_none(), "All Locations")
            .clicked()
        {
            state.location_filter = None;
        }
        for loc in StorageLocation::ALL {
            if ui
                .selectable_label(state.location_filter == Some(loc), loc.label())
                .clicked()
            {
                state.location_filter = Some(loc);
            }
        }
        ui.checkbox(&mut state.show_cleared, "Show cleared / voided");
    });
    ui.add_space(6.0);

    let q = state.search.trim().to_lowercase();
    let filtered: Vec<&StorageLot> = lots
        .iter()
        .filter(|l| state.show_cleared || matches!(l.status, StorageLotStatus::InStorage | StorageLotStatus::Partial))
        .filter(|l| state.location_filter.is_none_or(|loc| l.location == loc))
        .filter(|l| {
            q.is_empty()
                || matches_query(&q, &l.lot_no, None)
                || matches_query(&q, &l.party_name, None)
                || matches_query(&q, &l.commodity_name, None)
                || l.chamber
                    .as_deref()
                    .is_some_and(|c| c.to_lowercase().contains(&q))
        })
        .collect();

    TableBuilder::new(ui)
        .striped(true)
        .resizable(true)
        .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
        .column(Column::initial(78.0))
        .column(Column::initial(90.0))
        .column(Column::initial(150.0))
        .column(Column::initial(125.0))
        .column(Column::initial(115.0))
        .column(Column::initial(75.0))
        .column(Column::initial(55.0))
        .column(Column::initial(95.0))
        .column(Column::initial(85.0))
        .column(Column::remainder().at_least(130.0))
        .header(24.0, |mut h| {
            for col in [
                "Lot #",
                "Inward",
                "Party",
                "Fruit",
                "Location",
                "Rem / Init",
                "Days",
                "Est. Rent",
                "Status",
                "Actions",
            ] {
                h.col(|ui| {
                    ui.label(RichText::new(col).strong().size(11.5).color(p.text_muted));
                });
            }
        })
        .body(|body| {
            body.rows(26.0, filtered.len(), |mut row| {
                let lot = filtered[row.index()];
                let voided = lot.status == StorageLotStatus::Voided;
                row.col(|ui| {
                    ui.label(RichText::new(&lot.lot_no).strong());
                });
                row.col(|ui| {
                    ui.label(lot.inward_date.format("%d-%m-%Y").to_string());
                });
                row.col(|ui| {
                    ui.label(&lot.party_name);
                });
                row.col(|ui| {
                    ui.label(&lot.commodity_name);
                });
                row.col(|ui| {
                    let loc = match lot.chamber.as_deref() {
                        Some(ch) if !ch.is_empty() => format!("{} ({ch})", lot.location.label()),
                        _ => lot.location.label().to_string(),
                    };
                    ui.label(loc);
                });
                row.col(|ui| {
                    ui.label(format!("{}/{}", lot.remaining_qty, lot.initial_qty));
                });
                row.col(|ui| {
                    ui.label(format!("{}d", lot.days_stored(today)));
                });
                row.col(|ui| {
                    let paid_rent: Decimal = movements
                        .iter()
                        .filter(|m| m.lot_id == lot.id)
                        .map(|m| m.rent_charged)
                        .sum();
                    let est = lot.estimated_rent(today) + paid_rent;
                    ui.label(format_inr(est));
                });
                row.col(|ui| {
                    let sc = match lot.status {
                        StorageLotStatus::InStorage => p.inflow,
                        StorageLotStatus::Partial => p.accent,
                        StorageLotStatus::Cleared | StorageLotStatus::Voided => p.text_muted,
                    };
                    ui.label(RichText::new(lot.status.label()).size(11.5).color(sc));
                });
                row.col(|ui| {
                    ui.horizontal(|ui| {
                        if can_write && !voided && lot.remaining_qty > 0
                            && ui.small_button("Outward").clicked()
                        {
                            let est = lot.estimated_rent(today);
                            state.dispatch_target = Some(lot.clone());
                            state.out_date_text = Local::now().date_naive().format("%Y-%m-%d").to_string();
                            state.out_qty_text = lot.remaining_qty.to_string();
                            state.out_rent_text = format!("{:.2}", est);
                            state.out_notes.clear();
                            state.out_error = None;
                        }
                        if can_write && !voided && ui.small_button("Void").clicked() {
                            action = StorageAction::VoidLot(lot.id);
                        }
                    });
                });
            });
        });

    // Outward Dispatch Modal
    if let Some(target) = state.dispatch_target.clone() {
        let mut open = true;
        egui::Window::new(format!("Outward / Dispatch — {}", target.lot_no))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show(ui.ctx(), |ui| {
                ui.label(format!(
                    "{} • {} • Remaining: {} pkg(s) • {} days @ {}/pkg/day",
                    target.party_name,
                    target.commodity_name,
                    target.remaining_qty,
                    target.days_stored(today),
                    format_inr(target.rent_rate_per_pkg_day),
                ));
                ui.add_space(8.0);
                egui::Grid::new("storage_out_grid")
                    .num_columns(2)
                    .spacing([10.0, 6.0])
                    .show(ui, |ui| {
                        ui.label("Dispatch Date *");
                        crate::theme::date_input_with_picker(
                            ui,
                            "storage_outward_date",
                            &mut state.out_date_text,
                            104.0,
                        );
                        ui.end_row();

                        ui.label("Qty Out (Pkgs) *");
                        ui.add(egui::TextEdit::singleline(&mut state.out_qty_text).desired_width(130.0));
                        ui.end_row();

                        ui.label("Rent Charged (Rs)");
                        ui.add(egui::TextEdit::singleline(&mut state.out_rent_text).desired_width(130.0));
                        ui.end_row();

                        ui.label("Notes");
                        ui.add(egui::TextEdit::singleline(&mut state.out_notes).desired_width(200.0));
                        ui.end_row();
                    });
                if let Some(ref err) = state.out_error {
                    ui.add_space(4.0);
                    ui.label(RichText::new(err).color(p.outflow).size(11.5));
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(crate::theme::primary_button("Confirm Outward", p))
                        .clicked()
                    {
                        let d_res = NaiveDate::parse_from_str(state.out_date_text.trim(), "%Y-%m-%d");
                        let q_res = state.out_qty_text.trim().parse::<i32>();
                        let r_res = parse_amount(state.out_rent_text.trim());
                        match (d_res, q_res, r_res) {
                            (Ok(movement_date), Ok(qty_out), Ok(rent_charged))
                                if qty_out > 0 && qty_out <= target.remaining_qty =>
                            {
                                action = StorageAction::DispatchLot(StorageDispatchRequest {
                                    lot_id: target.id,
                                    movement_date,
                                    qty_out,
                                    rent_charged,
                                    notes: state.out_notes.clone(),
                                    created_by: actor.to_string(),
                                });
                                state.dispatch_target = None;
                            }
                            _ => {
                                state.out_error = Some(format!(
                                    "Enter valid date, qty (1..={}), and rent amount.",
                                    target.remaining_qty
                                ));
                            }
                        }
                    }
                    if ui.button("Cancel").clicked() {
                        state.dispatch_target = None;
                    }
                });
            });
        if !open {
            state.dispatch_target = None;
        }
    }

    action
}
