use crate::theme::Palette;
use counts_core::{
    BalanceSide, Commodity, CommodityUnit, Party, PartyType, format_balance_inr, format_inr,
    parse_amount,
};
use counts_db::{CommodityFormRequest, PartyFormRequest};
use eframe::egui::{self, RichText};
use egui_extras::{Column, TableBuilder};
use rust_decimal::Decimal;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MastersTab {
    Parties,
    Fruits,
}

pub enum MastersAction {
    None,
    Refresh,
    SaveParty {
        id: Option<Uuid>,
        req: PartyFormRequest,
    },
    SetPartyActive {
        party_id: Uuid,
        active: bool,
    },
    SaveCommodity {
        id: Option<Uuid>,
        req: CommodityFormRequest,
    },
    SetCommodityActive {
        commodity_id: Uuid,
        active: bool,
    },
    BulkImportCsv,
    SaveCsvTemplate,
}

pub struct MastersState {
    pub tab: MastersTab,

    // Parties filter & modal
    pub party_search: String,
    pub party_type_filter: Option<PartyType>,
    pub show_archived_parties: bool,
    pub party_form_open: bool,
    pub editing_party_id: Option<Uuid>,
    pub p_code: String,
    pub p_name: String,
    pub p_type: PartyType,
    pub p_city: String,
    pub p_phone: String,
    pub p_gstin: String,
    pub p_opening: String,
    pub p_opening_side: BalanceSide,
    pub p_credit_limit: String,
    pub p_notes: String,
    pub p_error: Option<String>,

    // Fruits filter & modal
    pub fruit_search: String,
    pub show_archived_fruits: bool,
    pub fruit_form_open: bool,
    pub editing_fruit_id: Option<Uuid>,
    pub f_code: String,
    pub f_name: String,
    pub f_unit: CommodityUnit,
    pub f_rate: String,
    pub f_hsn: String,
    pub f_gst: String,
    pub f_notes: String,
    pub f_error: Option<String>,
}

impl Default for MastersState {
    fn default() -> Self {
        Self {
            tab: MastersTab::Parties,
            party_search: String::new(),
            party_type_filter: None,
            show_archived_parties: true,
            party_form_open: false,
            editing_party_id: None,
            p_code: String::new(),
            p_name: String::new(),
            p_type: PartyType::Customer,
            p_city: String::new(),
            p_phone: String::new(),
            p_gstin: String::new(),
            p_opening: "0.00".into(),
            p_opening_side: BalanceSide::Dr,
            p_credit_limit: String::new(),
            p_notes: String::new(),
            p_error: None,
            fruit_search: String::new(),
            show_archived_fruits: true,
            fruit_form_open: false,
            editing_fruit_id: None,
            f_code: String::new(),
            f_name: String::new(),
            f_unit: CommodityUnit::Kg,
            f_rate: "0.00".into(),
            f_hsn: String::new(),
            f_gst: "0.00".into(),
            f_notes: String::new(),
            f_error: None,
        }
    }
}

impl MastersState {
    pub fn open_new_party(&mut self) {
        self.editing_party_id = None;
        self.p_code.clear();
        self.p_name.clear();
        self.p_type = PartyType::Customer;
        self.p_city.clear();
        self.p_phone.clear();
        self.p_gstin.clear();
        self.p_opening = "0.00".into();
        self.p_opening_side = BalanceSide::Dr;
        self.p_credit_limit.clear();
        self.p_notes.clear();
        self.p_error = None;
        self.party_form_open = true;
    }

    pub fn open_edit_party(&mut self, pt: &Party) {
        self.editing_party_id = Some(pt.id);
        self.p_code = pt.code.clone().unwrap_or_default();
        self.p_name = pt.name.clone();
        self.p_type = pt.party_type;
        self.p_city = pt.village_or_city.clone().unwrap_or_default();
        self.p_phone = pt.phone.clone().unwrap_or_default();
        self.p_gstin = pt.gstin.clone().unwrap_or_default();
        self.p_opening = format!("{:.2}", pt.opening_balance);
        self.p_opening_side = pt.opening_side;
        self.p_credit_limit = pt
            .credit_limit
            .map(|d| format!("{d:.2}"))
            .unwrap_or_default();
        self.p_notes = pt.notes.clone().unwrap_or_default();
        self.p_error = None;
        self.party_form_open = true;
    }

    pub fn open_new_fruit(&mut self) {
        self.editing_fruit_id = None;
        self.f_code.clear();
        self.f_name.clear();
        self.f_unit = CommodityUnit::Kg;
        self.f_rate = "0.00".into();
        self.f_hsn.clear();
        self.f_gst = "0.00".into();
        self.f_notes.clear();
        self.f_error = None;
        self.fruit_form_open = true;
    }

    pub fn open_edit_fruit(&mut self, c: &Commodity) {
        self.editing_fruit_id = Some(c.id);
        self.f_code = c.code.clone().unwrap_or_default();
        self.f_name = c.name.clone();
        self.f_unit = c.unit;
        self.f_rate = format!("{:.2}", c.default_rate);
        self.f_hsn = c.hsn_code.clone().unwrap_or_default();
        self.f_gst = format!("{:.2}", c.gst_rate_pct);
        self.f_notes = c.notes.clone().unwrap_or_default();
        self.f_error = None;
        self.fruit_form_open = true;
    }
}

pub fn show(
    ui: &mut egui::Ui,
    parties: &[Party],
    commodities: &[Commodity],
    state: &mut MastersState,
    p: Palette,
) -> MastersAction {
    let mut action = MastersAction::None;

    // Header
    ui.horizontal_wrapped(|ui| {
        ui.vertical(|ui| {
            ui.label(RichText::new("Parties & Fruits").size(22.0).strong());
            ui.label(
                RichText::new(
                    "Manage customers, suppliers, transporters, expenses & fruits",
                )
                .size(12.0)
                .color(p.text_muted),
            );
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let add_lbl = match state.tab {
                MastersTab::Parties => "+ New Party",
                MastersTab::Fruits => "+ New Fruit",
            };
            if ui
                .add(crate::theme::primary_button(add_lbl, p))
                .clicked()
            {
                match state.tab {
                    MastersTab::Parties => state.open_new_party(),
                    MastersTab::Fruits => state.open_new_fruit(),
                }
            }
            if ui
                .button("Bulk Import CSV…")
                .on_hover_text("Import fruits, customers, suppliers, transporters, direct/indirect expenses, and narrations from a CSV file")
                .clicked()
            {
                action = MastersAction::BulkImportCsv;
            }
            if ui
                .button("CSV Template")
                .on_hover_text("Save blank/sample CSV template for bulk import")
                .clicked()
            {
                action = MastersAction::SaveCsvTemplate;
            }
            if ui.button("Refresh").clicked() {
                action = MastersAction::Refresh;
            }
        });
    });

    ui.add_space(10.0);

    // Sub-tabs
    ui.horizontal(|ui| {
        let p_active = parties.iter().filter(|x| x.is_active).count();
        let f_active = commodities.iter().filter(|x| x.is_active).count();
        ui.selectable_value(
            &mut state.tab,
            MastersTab::Parties,
            format!("Parties ({p_active} active)"),
        );
        ui.selectable_value(
            &mut state.tab,
            MastersTab::Fruits,
            format!("Fruits ({f_active} active)"),
        );
    });

    ui.separator();
    ui.add_space(8.0);

    match state.tab {
        MastersTab::Parties => {
            if let Some(a) = show_parties_tab(ui, parties, state, p) {
                action = a;
            }
        }
        MastersTab::Fruits => {
            if let Some(a) = show_fruits_tab(ui, commodities, state, p) {
                action = a;
            }
        }
    }

    // Add / Edit Party Modal
    if state.party_form_open {
        let title = if state.editing_party_id.is_some() {
            "Edit Party"
        } else {
            "New Party"
        };
        let mut open = true;
        egui::Window::new(title)
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show(ui.ctx(), |ui| {
                egui::Grid::new("masters_party_form")
                    .num_columns(2)
                    .spacing([12.0, 8.0])
                    .show(ui, |ui| {
                        ui.label("Short Form / Code");
                        ui.add(
                            egui::TextEdit::singleline(&mut state.p_code)
                                .desired_width(140.0)
                                .hint_text("e.g. FM, RKP"),
                        );
                        ui.end_row();

                        ui.label("Name *");
                        ui.add(egui::TextEdit::singleline(&mut state.p_name).desired_width(250.0));
                        ui.end_row();

                        ui.label("Category *");
                        egui::ComboBox::from_id_salt("mp_type")
                            .selected_text(state.p_type.label())
                            .width(210.0)
                            .show_ui(ui, |ui| {
                                for pt in PartyType::ALL {
                                    ui.selectable_value(&mut state.p_type, pt, pt.label());
                                }
                            });
                        ui.end_row();

                        ui.label("City / Village");
                        ui.add(egui::TextEdit::singleline(&mut state.p_city).desired_width(250.0));
                        ui.end_row();

                        ui.label("Phone");
                        ui.add(egui::TextEdit::singleline(&mut state.p_phone).desired_width(250.0));
                        ui.end_row();

                        ui.label("GSTIN");
                        ui.add(
                            egui::TextEdit::singleline(&mut state.p_gstin)
                                .desired_width(250.0)
                                .hint_text("Optional"),
                        );
                        ui.end_row();

                        ui.label("Opening Bal. (₹)");
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut state.p_opening)
                                    .desired_width(130.0)
                                    .hint_text("0.00"),
                            );
                            ui.radio_value(&mut state.p_opening_side, BalanceSide::Dr, "Dr");
                            ui.radio_value(&mut state.p_opening_side, BalanceSide::Cr, "Cr");
                        });
                        ui.end_row();

                        ui.label("Credit Limit (₹)");
                        ui.add(
                            egui::TextEdit::singleline(&mut state.p_credit_limit)
                                .desired_width(160.0)
                                .hint_text("Optional"),
                        );
                        ui.end_row();

                        ui.label("Notes");
                        ui.add(
                            egui::TextEdit::multiline(&mut state.p_notes)
                                .desired_width(250.0)
                                .desired_rows(2),
                        );
                        ui.end_row();
                    });

                if let Some(ref err) = state.p_error {
                    ui.add_space(6.0);
                    ui.label(RichText::new(err).color(p.outflow).size(11.5));
                }

                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(crate::theme::primary_button("Save Party", p))
                        .clicked()
                    {
                        match build_party_req(state) {
                            Ok(req) => {
                                action = MastersAction::SaveParty {
                                    id: state.editing_party_id,
                                    req,
                                };
                                state.party_form_open = false;
                            }
                            Err(e) => state.p_error = Some(e),
                        }
                    }
                    if ui.button("Cancel").clicked() {
                        state.party_form_open = false;
                    }
                });
            });
        if !open {
            state.party_form_open = false;
        }
    }

    // Add / Edit Fruit Modal
    if state.fruit_form_open {
        let title = if state.editing_fruit_id.is_some() {
            "Edit Fruit"
        } else {
            "New Fruit"
        };
        let mut open = true;
        egui::Window::new(title)
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show(ui.ctx(), |ui| {
                egui::Grid::new("masters_fruit_form")
                    .num_columns(2)
                    .spacing([12.0, 8.0])
                    .show(ui, |ui| {
                        ui.label("Short Form / Code");
                        ui.add(
                            egui::TextEdit::singleline(&mut state.f_code)
                                .desired_width(120.0)
                                .hint_text("e.g. AM, NG"),
                        );
                        ui.end_row();

                        ui.label("Fruit Name *");
                        ui.add(
                            egui::TextEdit::singleline(&mut state.f_name)
                                .desired_width(240.0)
                                .hint_text("e.g. Alphonso Mango"),
                        );
                        ui.end_row();

                        ui.label("Default Unit");
                        egui::ComboBox::from_id_salt("mf_unit")
                            .selected_text(state.f_unit.label())
                            .width(140.0)
                            .show_ui(ui, |ui| {
                                for u in CommodityUnit::ALL {
                                    ui.selectable_value(&mut state.f_unit, u, u.label());
                                }
                            });
                        ui.end_row();

                        ui.label("Default Rate (₹)");
                        ui.add(
                            egui::TextEdit::singleline(&mut state.f_rate)
                                .desired_width(140.0)
                                .hint_text("0.00"),
                        );
                        ui.end_row();

                        ui.label("HSN Code");
                        ui.add(
                            egui::TextEdit::singleline(&mut state.f_hsn)
                                .desired_width(140.0)
                                .hint_text("Optional"),
                        );
                        ui.end_row();

                        ui.label("GST Rate (%)");
                        ui.add(
                            egui::TextEdit::singleline(&mut state.f_gst)
                                .desired_width(110.0)
                                .hint_text("0.00"),
                        );
                        ui.end_row();

                        ui.label("Notes");
                        ui.add(
                            egui::TextEdit::multiline(&mut state.f_notes)
                                .desired_width(240.0)
                                .desired_rows(2),
                        );
                        ui.end_row();
                    });

                if let Some(ref err) = state.f_error {
                    ui.add_space(6.0);
                    ui.label(RichText::new(err).color(p.outflow).size(11.5));
                }

                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(crate::theme::primary_button("Save Fruit", p))
                        .clicked()
                    {
                        match build_fruit_req(state) {
                            Ok(req) => {
                                action = MastersAction::SaveCommodity {
                                    id: state.editing_fruit_id,
                                    req,
                                };
                                state.fruit_form_open = false;
                            }
                            Err(e) => state.f_error = Some(e),
                        }
                    }
                    if ui.button("Cancel").clicked() {
                        state.fruit_form_open = false;
                    }
                });
            });
        if !open {
            state.fruit_form_open = false;
        }
    }

    action
}

fn show_parties_tab(
    ui: &mut egui::Ui,
    parties: &[Party],
    state: &mut MastersState,
    p: Palette,
) -> Option<MastersAction> {
    let mut action = None;

    ui.horizontal_wrapped(|ui| {
        ui.add(
            egui::TextEdit::singleline(&mut state.party_search)
                .desired_width(220.0)
                .hint_text("Search name, city, phone..."),
        );
        ui.separator();
        if ui
            .selectable_label(state.party_type_filter.is_none(), "All")
            .clicked()
        {
            state.party_type_filter = None;
        }
        for pt in [
            PartyType::Customer,
            PartyType::Supplier,
            PartyType::Transporter,
            PartyType::Expenses,
            PartyType::Farmer,
            PartyType::Buyer,
            PartyType::Trader,
            PartyType::Staff,
            PartyType::Bank,
            PartyType::Other,
        ] {
            if ui
                .selectable_label(state.party_type_filter == Some(pt), pt.label())
                .clicked()
            {
                state.party_type_filter = Some(pt);
            }
        }
        ui.separator();
        ui.checkbox(&mut state.show_archived_parties, "Show archived");
    });

    ui.add_space(8.0);

    let q = state.party_search.trim();
    let ql = q.to_lowercase();
    let rows: Vec<&Party> = parties
        .iter()
        .filter(|pt| state.show_archived_parties || pt.is_active)
        .filter(|pt| state.party_type_filter.is_none_or(|f| pt.party_type == f))
        .filter(|pt| {
            q.is_empty()
                || counts_core::matches_query(q, &pt.name, pt.code.as_deref())
                || pt
                    .village_or_city
                    .as_deref()
                    .unwrap_or("")
                    .to_lowercase()
                    .contains(&ql)
                || pt.phone.as_deref().unwrap_or("").to_lowercase().contains(&ql)
        })
        .collect();

    egui::Frame::new()
        .fill(p.bg_card)
        .stroke(egui::Stroke::new(1.0, p.border))
        .corner_radius(egui::CornerRadius::same(8))
        .inner_margin(egui::Margin::same(10))
        .show(ui, |ui| {
            if rows.is_empty() {
                ui.add_space(20.0);
                ui.vertical_centered(|ui| {
                    ui.label(
                        RichText::new("No parties match this filter.").color(p.text_muted),
                    );
                });
                ui.add_space(20.0);
                return;
            }

            egui::ScrollArea::horizontal()
                .id_salt("masters_parties_hscroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    TableBuilder::new(ui)
                        .id_salt("masters_parties_table")
                        .striped(true)
                        .resizable(true)
                        .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                        .column(Column::initial(60.0).at_least(48.0)) // Code
                        .column(Column::initial(150.0).at_least(110.0)) // Name
                        .column(Column::initial(90.0).at_least(76.0)) // Category
                        .column(Column::initial(96.0).at_least(74.0)) // City
                        .column(Column::initial(96.0).at_least(76.0)) // Phone
                        .column(Column::initial(100.0).at_least(84.0)) // Opening
                        .column(Column::remainder().at_least(70.0)) // Status
                        .column(Column::initial(114.0).at_least(104.0)) // Actions
                        .header(24.0, |mut header| {
                            for lbl in [
                                "Code",
                                "Name",
                                "Category",
                                "City / Village",
                                "Phone",
                                "Opening Bal.",
                                "Status",
                                "Actions",
                            ] {
                                header.col(|ui| {
                                    ui.label(RichText::new(lbl).strong().size(11.5));
                                });
                            }
                        })
                .body(|mut body| {
                    for pt in rows {
                        body.row(30.0, |mut r| {
                            r.col(|ui| {
                                ui.label(
                                    RichText::new(pt.code.as_deref().unwrap_or("—"))
                                        .monospace()
                                        .size(11.5)
                                        .color(if pt.code.is_some() { p.accent } else { p.text_muted }),
                                );
                            });
                            r.col(|ui| {
                                let rt = RichText::new(&pt.name).strong().size(12.0);
                                ui.label(if pt.is_active {
                                    rt
                                } else {
                                    rt.color(p.text_muted).strikethrough()
                                });
                            });
                            r.col(|ui| {
                                ui.label(
                                    RichText::new(pt.party_type.label())
                                        .size(11.5)
                                        .color(p.accent),
                                );
                            });
                            r.col(|ui| {
                                ui.label(
                                    RichText::new(pt.village_or_city.as_deref().unwrap_or("-"))
                                        .size(11.5)
                                        .color(p.text_muted),
                                );
                            });
                            r.col(|ui| {
                                ui.label(
                                    RichText::new(pt.phone.as_deref().unwrap_or("-"))
                                        .size(11.5)
                                        .color(p.text_muted),
                                );
                            });
                            r.col(|ui| {
                                ui.label(
                                    RichText::new(format_balance_inr(
                                        pt.opening_balance,
                                        pt.opening_side,
                                    ))
                                    .monospace()
                                    .size(11.5),
                                );
                            });
                            r.col(|ui| {
                                if pt.is_active {
                                    ui.label(RichText::new("Active").size(11.0).color(p.inflow));
                                } else {
                                    ui.label(RichText::new("Archived").size(11.0).color(p.outflow));
                                }
                            });
                            r.col(|ui| {
                                ui.horizontal(|ui| {
                                    if ui.small_button("Edit").clicked() {
                                        state.open_edit_party(pt);
                                    }
                                    if pt.is_active {
                                        if ui.small_button("Archive").clicked() {
                                            action = Some(MastersAction::SetPartyActive {
                                                party_id: pt.id,
                                                active: false,
                                            });
                                        }
                                    } else if ui.small_button("Restore").clicked() {
                                        action = Some(MastersAction::SetPartyActive {
                                            party_id: pt.id,
                                            active: true,
                                        });
                                    }
                                });
                            });
                        });
                    }
                });
                });
        });

    action
}

fn show_fruits_tab(
    ui: &mut egui::Ui,
    commodities: &[Commodity],
    state: &mut MastersState,
    p: Palette,
) -> Option<MastersAction> {
    let mut action = None;

    ui.horizontal_wrapped(|ui| {
        ui.add(
            egui::TextEdit::singleline(&mut state.fruit_search)
                .desired_width(240.0)
                .hint_text("Search fruit name, HSN, notes..."),
        );
        ui.checkbox(&mut state.show_archived_fruits, "Show archived");
    });

    ui.add_space(8.0);

    let q = state.fruit_search.trim();
    let ql = q.to_lowercase();
    let rows: Vec<&Commodity> = commodities
        .iter()
        .filter(|c| state.show_archived_fruits || c.is_active)
        .filter(|c| {
            q.is_empty()
                || counts_core::matches_query(q, &c.name, c.code.as_deref())
                || c.hsn_code.as_deref().unwrap_or("").to_lowercase().contains(&ql)
                || c.notes.as_deref().unwrap_or("").to_lowercase().contains(&ql)
        })
        .collect();

    egui::Frame::new()
        .fill(p.bg_card)
        .stroke(egui::Stroke::new(1.0, p.border))
        .corner_radius(egui::CornerRadius::same(8))
        .inner_margin(egui::Margin::same(10))
        .show(ui, |ui| {
            if rows.is_empty() {
                ui.add_space(20.0);
                ui.vertical_centered(|ui| {
                    ui.label(
                        RichText::new("No fruits match this filter.").color(p.text_muted),
                    );
                });
                ui.add_space(20.0);
                return;
            }

            egui::ScrollArea::horizontal()
                .id_salt("masters_fruits_hscroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    TableBuilder::new(ui)
                        .id_salt("masters_fruits_table")
                        .striped(true)
                        .resizable(true)
                        .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                        .column(Column::initial(60.0).at_least(48.0)) // Code
                        .column(Column::initial(160.0).at_least(110.0)) // Fruit
                        .column(Column::initial(72.0).at_least(58.0)) // Unit
                        .column(Column::initial(100.0).at_least(80.0)) // Default Rate
                        .column(Column::initial(76.0).at_least(60.0)) // HSN
                        .column(Column::initial(64.0).at_least(52.0)) // GST %
                        .column(Column::remainder().at_least(90.0)) // Notes / Status
                        .column(Column::initial(114.0).at_least(104.0)) // Actions
                .header(24.0, |mut header| {
                    for lbl in [
                        "Code",
                        "Fruit / Commodity",
                        "Unit",
                        "Default Rate",
                        "HSN",
                        "GST %",
                        "Status / Notes",
                        "Actions",
                    ] {
                        header.col(|ui| {
                            ui.label(RichText::new(lbl).strong().size(11.5));
                        });
                    }
                })
                .body(|mut body| {
                    for c in rows {
                        body.row(30.0, |mut r| {
                            r.col(|ui| {
                                ui.label(
                                    RichText::new(c.code.as_deref().unwrap_or("—"))
                                        .monospace()
                                        .size(11.5)
                                        .color(if c.code.is_some() { p.accent } else { p.text_muted }),
                                );
                            });
                            r.col(|ui| {
                                let rt = RichText::new(&c.name).strong().size(12.0);
                                ui.label(if c.is_active {
                                    rt
                                } else {
                                    rt.color(p.text_muted).strikethrough()
                                });
                            });
                            r.col(|ui| {
                                ui.label(RichText::new(c.unit.label()).size(11.5));
                            });
                            r.col(|ui| {
                                ui.label(
                                    RichText::new(format_inr(c.default_rate))
                                        .monospace()
                                        .size(11.5),
                                );
                            });
                            r.col(|ui| {
                                ui.label(
                                    RichText::new(c.hsn_code.as_deref().unwrap_or("-"))
                                        .size(11.5)
                                        .color(p.text_muted),
                                );
                            });
                            r.col(|ui| {
                                ui.label(
                                    RichText::new(format!("{}%", c.gst_rate_pct.normalize()))
                                        .size(11.5)
                                        .color(p.text_muted),
                                );
                            });
                            r.col(|ui| {
                                let status = if c.is_active { "Active" } else { "Archived" };
                                let col = if c.is_active { p.inflow } else { p.outflow };
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(status).size(11.0).color(col));
                                    if let Some(ref nt) =
                                        c.notes.as_deref().filter(|s| !s.trim().is_empty())
                                    {
                                        ui.label(
                                            RichText::new(format!("• {nt}"))
                                                .size(11.0)
                                                .color(p.text_muted),
                                        );
                                    }
                                });
                            });
                            r.col(|ui| {
                                ui.horizontal(|ui| {
                                    if ui.small_button("Edit").clicked() {
                                        state.open_edit_fruit(c);
                                    }
                                    if c.is_active {
                                        if ui.small_button("Archive").clicked() {
                                            action = Some(MastersAction::SetCommodityActive {
                                                commodity_id: c.id,
                                                active: false,
                                            });
                                        }
                                    } else if ui.small_button("Restore").clicked() {
                                        action = Some(MastersAction::SetCommodityActive {
                                            commodity_id: c.id,
                                            active: true,
                                        });
                                    }
                                });
                            });
                        });
                    }
                });
                });
        });

    action
}

fn build_party_req(state: &MastersState) -> Result<PartyFormRequest, String> {
    let name = state.p_name.trim();
    if name.is_empty() {
        return Err("Enter a party name.".into());
    }
    let opening_balance = if state.p_opening.trim().is_empty() {
        Decimal::ZERO
    } else {
        parse_amount(&state.p_opening).map_err(|e| format!("Invalid opening balance: {e}"))?
    };
    let credit_limit = if state.p_credit_limit.trim().is_empty() {
        None
    } else {
        Some(
            parse_amount(&state.p_credit_limit)
                .map_err(|e| format!("Invalid credit limit: {e}"))?,
        )
    };
    let opt = |s: &str| {
        let t = s.trim();
        if t.is_empty() {
            None
        } else {
            Some(t.to_string())
        }
    };
    Ok(PartyFormRequest {
        code: opt(&state.p_code),
        name: name.to_string(),
        party_type: state.p_type,
        village_or_city: opt(&state.p_city),
        phone: opt(&state.p_phone),
        gstin: opt(&state.p_gstin),
        opening_balance,
        opening_side: state.p_opening_side,
        credit_limit,
        notes: opt(&state.p_notes),
    })
}

fn build_fruit_req(state: &MastersState) -> Result<CommodityFormRequest, String> {
    let name = state.f_name.trim();
    if name.is_empty() {
        return Err("Enter a fruit / commodity name.".into());
    }
    let default_rate = if state.f_rate.trim().is_empty() {
        Decimal::ZERO
    } else {
        parse_amount(&state.f_rate).map_err(|e| format!("Invalid default rate: {e}"))?
    };
    let gst_rate_pct = if state.f_gst.trim().is_empty() {
        Decimal::ZERO
    } else {
        parse_amount(&state.f_gst).map_err(|e| format!("Invalid GST rate: {e}"))?
    };
    let opt = |s: &str| {
        let t = s.trim();
        if t.is_empty() {
            None
        } else {
            Some(t.to_string())
        }
    };
    Ok(CommodityFormRequest {
        code: opt(&state.f_code),
        name: name.to_string(),
        unit: state.f_unit,
        default_rate,
        hsn_code: opt(&state.f_hsn),
        gst_rate_pct,
        notes: opt(&state.f_notes),
    })
}
