use super::*;

#[derive(Clone, Copy)]
enum TradeAfterPost {
    None,
    Print,
    WhatsApp,
}

impl CountsApp {
    pub(super) fn refresh_dispatches(&mut self) {
        let disp_res = {
            let Some(ref backend) = self.backend else {
                return;
            };
            backend.load_dispatches_range(
                self.dispatch_state.from_date,
                self.dispatch_state.to_date,
            )
        };
        match disp_res {
            Ok(list) => self.dispatches = list,
            Err(e) => self.notify(format!("Failed to load dispatches: {e}"), true),
        }
    }

    pub(super) fn handle_dispatch_action(&mut self, action: DispatchAction) {
        let actor = self.current_actor();
        let ws = self.config.workstation_label.clone();
        match action {
            DispatchAction::None => {}
            DispatchAction::Refresh => self.refresh_dispatches(),
            DispatchAction::Post(mut req) => {
                if !self.require_write() {
                    return;
                }
                req.created_by = actor;
                req.workstation = Some(ws);
                if let Some(ref mut backend) = self.backend {
                    match backend.post_dispatch(req) {
                        Ok(d) => {
                            self.dispatch_state.clear_form(self.selected_date);
                            self.live_last_refresh = Some(Instant::now());
                            self.refresh_snapshot();
                            self.notify(
                                format!("Saved {} (Vehicle {})", d.display_number(), d.vehicle_no),
                                false,
                            );
                        }
                        Err(e) => self.dispatch_state.form_error = Some(e.to_string()),
                    }
                }
            }
            DispatchAction::UpdateStatus {
                dispatch_id,
                status,
            } => {
                if !self.require_write() {
                    return;
                }
                if let Some(ref mut backend) = self.backend {
                    match backend.update_dispatch_status(dispatch_id, status, &actor, Some(&ws)) {
                        Ok(()) => {
                            self.refresh_dispatches();
                            self.notify(format!("Dispatch marked {}", status.label()), false);
                        }
                        Err(e) => self.notify(format!("Status update failed: {e}"), true),
                    }
                }
            }
            DispatchAction::Void {
                dispatch_id,
                reason,
            } => {
                if !self.require_write() {
                    return;
                }
                if let Some(ref mut backend) = self.backend {
                    match backend.void_dispatch(dispatch_id, &reason, &actor, Some(&ws)) {
                        Ok(()) => {
                            self.live_last_refresh = Some(Instant::now());
                            self.refresh_snapshot();
                            self.notify("Dispatch voided & linked freight reversed", false);
                        }
                        Err(e) => self.notify(format!("Void failed: {e}"), true),
                    }
                }
            }
            DispatchAction::SavePdf(dispatch) => {
                let Some(ref snap) = self.snapshot else {
                    return;
                };
                let bytes = render_dispatch_pdf(&snap.firm, &dispatch, PageSize::A4);
                let name = format!("{}.pdf", dispatch.display_number());
                self.save_bytes_dialog(&name, &bytes, "PDF Document", "pdf");
            }
            DispatchAction::PrintPdf(dispatch) => {
                let Some(ref snap) = self.snapshot else {
                    return;
                };
                let bytes = render_dispatch_pdf(&snap.firm, &dispatch, PageSize::A5);
                let name = format!("{}-print.pdf", dispatch.display_number());
                self.print_pdf_bytes(&name, &bytes);
            }
            DispatchAction::PrintThermal(dispatch) => {
                let Some(ref snap) = self.snapshot else {
                    return;
                };
                let tw = ThermalWidth::from_mm(self.config.thermal_width_mm);
                let bytes = render_dispatch_escpos(&snap.firm, &dispatch, tw);
                let name = format!("{}-gatepass.bin", dispatch.display_number());
                self.send_thermal_escpos(&name, &bytes);
            }
            DispatchAction::ExportCsv(rows) => {
                let bytes = export_dispatches_csv(&rows);
                let name = format!("dispatches-{}.csv", self.selected_date.format("%Y-%m-%d"));
                self.save_bytes_dialog(&name, &bytes, "CSV Spreadsheet", "csv");
            }
        }
    }

    pub(super) fn refresh_credit_notes(&mut self) {
        let cn_res = {
            let Some(ref backend) = self.backend else {
                return;
            };
            backend.load_credit_notes_range(
                self.credit_notes_state.from_date,
                self.credit_notes_state.to_date,
            )
        };
        match cn_res {
            Ok(list) => self.credit_notes = list,
            Err(e) => self.notify(format!("Failed to load credit notes: {e}"), true),
        }
    }

    pub(super) fn handle_credit_notes_action(&mut self, action: CreditNotesAction) {
        let actor = self.current_actor();
        let ws = self.config.workstation_label.clone();
        match action {
            CreditNotesAction::None => {}
            CreditNotesAction::Refresh => {
                self.refresh_credit_notes();
            }
            CreditNotesAction::Post(mut req) => {
                if !self.require_write() {
                    return;
                }
                req.created_by = actor;
                req.workstation = Some(ws);
                if let Some(ref mut backend) = self.backend {
                    match backend.post_credit_note(req) {
                        Ok(note) => {
                            self.credit_notes_state.clear_form(self.selected_date);
                            self.live_last_refresh = Some(Instant::now());
                            self.refresh_snapshot();
                            self.notify(
                                format!(
                                    "Issued {} for {} (ledger & P&L updated)",
                                    note.display_number(),
                                    note.party_name
                                ),
                                false,
                            );
                        }
                        Err(e) => self.credit_notes_state.form_error = Some(e.to_string()),
                    }
                }
            }
            CreditNotesAction::Void { note_id, reason } => {
                if !self.require_write() {
                    return;
                }
                if let Some(ref mut backend) = self.backend {
                    match backend.void_credit_note(note_id, &reason, &actor, Some(&ws)) {
                        Ok(()) => {
                            self.live_last_refresh = Some(Instant::now());
                            self.refresh_snapshot();
                            self.notify("Note voided and ledger entry reversed", false);
                        }
                        Err(e) => self.notify(format!("Void failed: {e}"), true),
                    }
                }
            }
            CreditNotesAction::SavePdf(note) => {
                let Some(ref snap) = self.snapshot else {
                    return;
                };
                let bytes = render_credit_note_pdf(&snap.firm, &note, PageSize::A4);
                let name = format!("{}.pdf", note.display_number());
                self.save_bytes_dialog(&name, &bytes, "PDF Document", "pdf");
            }
            CreditNotesAction::PrintPdf(note) => {
                let Some(ref snap) = self.snapshot else {
                    return;
                };
                let bytes = render_credit_note_pdf(&snap.firm, &note, PageSize::A5);
                let name = format!("{}-print.pdf", note.display_number());
                self.print_pdf_bytes(&name, &bytes);
            }
            CreditNotesAction::ExportCsv(rows) => {
                let bytes = export_credit_notes_csv(&rows);
                let name = format!("credit-notes-{}.csv", self.selected_date.format("%Y-%m-%d"));
                self.save_bytes_dialog(&name, &bytes, "CSV Spreadsheet", "csv");
            }
        }
    }

    pub(super) fn refresh_receipts(&mut self) {
        let Some(ref backend) = self.backend else {
            return;
        };
        match backend.load_vouchers_range(
            VoucherSection::Receipts.voucher_types(),
            self.receipts_state.from_date,
            self.receipts_state.to_date,
        ) {
            Ok(list) => self.receipts = list,
            Err(e) => self.notify(format!("Failed to load receipts: {e}"), true),
        }
    }

    pub(super) fn refresh_payments(&mut self) {
        let Some(ref backend) = self.backend else {
            return;
        };
        match backend.load_vouchers_range(
            VoucherSection::Payments.voucher_types(),
            self.payments_state.from_date,
            self.payments_state.to_date,
        ) {
            Ok(list) => self.payments = list,
            Err(e) => self.notify(format!("Failed to load payments: {e}"), true),
        }
    }

    pub(super) fn refresh_purchases(&mut self) {
        let Some(ref backend) = self.backend else {
            return;
        };
        match backend.load_trades_range(self.purchase_state.from_date, self.purchase_state.to_date)
        {
            Ok(list) => self.purchase_trades = list,
            Err(e) => self.notify(format!("Failed to load purchases: {e}"), true),
        }
        self.refresh_inventory_lots();
    }

    pub(super) fn refresh_sales(&mut self) {
        let Some(ref backend) = self.backend else {
            return;
        };
        match backend.load_trades_range(self.sale_state.from_date, self.sale_state.to_date) {
            Ok(list) => self.sale_trades = list,
            Err(e) => self.notify(format!("Failed to load sales: {e}"), true),
        }
        self.refresh_inventory_lots();
    }

    pub(super) fn refresh_inventory_lots(&mut self) {
        let Some(ref backend) = self.backend else {
            return;
        };
        let today = chrono::Local::now().date_naive();
        let from = chrono::NaiveDate::from_ymd_opt(2020, 1, 1).unwrap_or(today);
        if let Ok(all_trades) = backend.load_trades_range(from, today) {
            self.inventory_lots = counts_core::build_inventory_lots(&all_trades);
            self.last_party_rates = counts_core::build_last_party_rates(&all_trades);
        }
    }

    pub(super) fn refresh_journals(&mut self) {
        let Some(ref backend) = self.backend else {
            return;
        };
        match backend.load_vouchers_range(
            &[VoucherType::Journal],
            self.journal_state.from_date,
            self.journal_state.to_date,
        ) {
            Ok(list) => self.journals = list,
            Err(e) => self.notify(format!("Failed to load journals: {e}"), true),
        }
    }

    pub(super) fn handle_voucher_action(&mut self, section: VoucherSection, action: VoucherViewAction) {
        let actor = self.current_actor();
        let ws = self.config.workstation_label.clone();
        match action {
            VoucherViewAction::None => {}
            VoucherViewAction::ChangeDateRange { from, to } => match section {
                VoucherSection::Receipts => {
                    self.receipts_state.from_date = from;
                    self.receipts_state.to_date = to;
                    self.refresh_receipts();
                }
                VoucherSection::Payments => {
                    self.payments_state.from_date = from;
                    self.payments_state.to_date = to;
                    self.refresh_payments();
                }
            },
            VoucherViewAction::Refresh => {
                self.refresh_snapshot();
                self.notify(format!("{} refreshed", section.title()), false);
            }
            VoucherViewAction::PostVoucher(req) => {
                self.post_single_voucher(section, req, false);
            }
            VoucherViewAction::PostVoucherAndPrint(req) => {
                self.post_single_voucher(section, req, true);
            }
            VoucherViewAction::PostBulkVouchers(reqs) => {
                if !self.require_write() {
                    return;
                }
                let count = reqs.len();
                let mut posted = 0usize;
                let mut last_err = None;
                if let Some(ref mut backend) = self.backend {
                    for mut req in reqs {
                        req.created_by = actor.clone();
                        req.workstation = Some(ws.clone());
                        match backend.post_voucher(req) {
                            Ok(_) => posted += 1,
                            Err(e) => {
                                last_err = Some(e.to_string());
                                break;
                            }
                        }
                    }
                }
                if posted > 0 {
                    let default_acc = self.receipts_state.bank_cash_account_id;
                    self.receipts_state.clear_bulk(self.selected_date, default_acc);
                    self.refresh_snapshot();
                    self.notify(format!("Posted {posted}/{count} bulk receipts"), false);
                }
                if let Some(err) = last_err {
                    self.receipts_state.form_error = Some(err);
                }
            }
            VoucherViewAction::CreateParty(req) => {
                if !self.require_masters() {
                    return;
                }
                if let Some(ref mut backend) = self.backend {
                    match backend.create_party(req) {
                        Ok(pt) => {
                            match section {
                                VoucherSection::Receipts => {
                                    self.receipts_state.party_id = Some(pt.id)
                                }
                                VoucherSection::Payments => {
                                    self.payments_state.party_id = Some(pt.id)
                                }
                            }
                            self.refresh_snapshot();
                            self.notify(format!("Added party '{}'", pt.name), false);
                        }
                        Err(e) => self.notify(format!("Failed to add party: {e}"), true),
                    }
                }
            }
            VoucherViewAction::VoidVoucher { voucher_id, reason } => {
                if !self.require_write() {
                    return;
                }
                if let Some(ref mut backend) = self.backend {
                    match backend.void_voucher(voucher_id, &reason, &actor, Some(&ws)) {
                        Ok(()) => {
                            self.refresh_snapshot();
                            self.notify("Voucher voided & ledger reversed", false);
                        }
                        Err(e) => self.notify(format!("Void failed: {e}"), true),
                    }
                }
            }
            VoucherViewAction::DeleteVoucher(voucher_id) => {
                if !self.require_masters() {
                    return;
                }
                if let Some(ref mut backend) = self.backend {
                    match backend.delete_voucher(voucher_id, &actor, Some(&ws)) {
                        Ok(()) => {
                            self.refresh_snapshot();
                            self.notify("Entry permanently deleted", false);
                        }
                        Err(e) => self.notify(format!("Delete failed: {e}"), true),
                    }
                }
            }
            VoucherViewAction::SaveThermalEscpos(v) => {
                let Some(ref snap) = self.snapshot else {
                    return;
                };
                let width = ThermalWidth::from_mm(self.config.thermal_width_mm);
                let bytes = render_voucher_escpos(&snap.firm, &v, width);
                let name = format!("{}-thermal.bin", v.display_number());
                self.send_thermal_escpos(&name, &bytes);
            }
            VoucherViewAction::SaveVoucherPdf(v) => {
                let Some(ref snap) = self.snapshot else {
                    return;
                };
                let bytes = render_voucher_pdf(&snap.firm, &v, PageSize::A4);
                let name = format!("{}.pdf", v.display_number());
                self.save_bytes_dialog(&name, &bytes, "PDF Document", "pdf");
            }
            VoucherViewAction::PrintVoucherPdf(v) => {
                let Some(ref snap) = self.snapshot else {
                    return;
                };
                let bytes = render_voucher_pdf(&snap.firm, &v, PageSize::A5);
                let name = format!("{}-print.pdf", v.display_number());
                self.print_pdf_bytes(&name, &bytes);
            }
            VoucherViewAction::ExportCsv(rows) => {
                let kind = match section {
                    VoucherSection::Receipts => "receipts",
                    VoucherSection::Payments => "payments",
                };
                let bytes = export_vouchers_csv(&rows);
                let name = format!("{kind}-{}.csv", self.selected_date.format("%Y-%m-%d"));
                self.save_bytes_dialog(&name, &bytes, "CSV Spreadsheet", "csv");
            }
        }
    }

    pub(super) fn handle_trade_action(&mut self, section: TradeSection, action: TradeViewAction) {
        let actor = self.current_actor();
        let ws = self.config.workstation_label.clone();
        match action {
            TradeViewAction::None => {}
            TradeViewAction::ChangeDateRange { from, to } => match section {
                TradeSection::Purchase => {
                    self.purchase_state.from_date = from;
                    self.purchase_state.to_date = to;
                    self.refresh_purchases();
                }
                TradeSection::Sale => {
                    self.sale_state.from_date = from;
                    self.sale_state.to_date = to;
                    self.refresh_sales();
                }
            },
            TradeViewAction::Refresh => {
                self.refresh_snapshot();
                self.notify(format!("{} refreshed", section.title()), false);
            }
            TradeViewAction::PostTrade(req) => {
                self.post_single_trade(section, req, TradeAfterPost::None);
            }
            TradeViewAction::PostTradeAndPrint(req) => {
                self.post_single_trade(section, req, TradeAfterPost::Print);
            }
            TradeViewAction::PostTradeAndWhatsApp(req) => {
                self.post_single_trade(section, req, TradeAfterPost::WhatsApp);
            }
            TradeViewAction::PostBulkTrades(reqs) => {
                if !self.require_write() {
                    return;
                }
                let mut posted = 0usize;
                let mut grand_total = rust_decimal::Decimal::ZERO;
                let mut err_msg: Option<String> = None;
                if let Some(ref mut backend) = self.backend {
                    for mut req in reqs {
                        req.created_by = actor.clone();
                        req.workstation = Some(ws.clone());
                        match backend.post_trade(req) {
                            Ok(t) => {
                                posted += 1;
                                grand_total += t.gross_amount;
                            }
                            Err(e) => {
                                err_msg = Some(e.to_string());
                                break;
                            }
                        }
                    }
                }
                if let Some(err) = err_msg {
                    match section {
                        TradeSection::Purchase => self.purchase_state.form_error = Some(err.clone()),
                        TradeSection::Sale => self.sale_state.form_error = Some(err.clone()),
                    }
                    if posted > 0 {
                        self.refresh_snapshot();
                    }
                    self.notify(
                        format!("Posted {posted} bill(s), stopped on error: {err}"),
                        true,
                    );
                } else {
                    match section {
                        TradeSection::Purchase => self.purchase_state.clear_bulk(),
                        TradeSection::Sale => self.sale_state.clear_bulk(),
                    }
                    self.refresh_snapshot();
                    self.notify(
                        format!(
                            "Bulk posted {posted} {} bill(s) totaling {}",
                            section.title().to_lowercase(),
                            counts_core::format_inr(grand_total)
                        ),
                        false,
                    );
                }
            }
            TradeViewAction::VoidTrade { trade_id, reason } => {
                if !self.require_write() {
                    return;
                }
                if let Some(ref mut backend) = self.backend {
                    match backend.void_trade(trade_id, &reason, &actor, Some(&ws)) {
                        Ok(()) => {
                            self.refresh_snapshot();
                            self.notify("Bill voided & ledger journal reversed", false);
                        }
                        Err(e) => self.notify(format!("Void failed: {e}"), true),
                    }
                }
            }
            TradeViewAction::DeleteTrade(trade_id) => {
                if !self.require_masters() {
                    return;
                }
                if let Some(ref mut backend) = self.backend {
                    match backend.delete_trade(trade_id, &actor, Some(&ws)) {
                        Ok(()) => {
                            self.refresh_snapshot();
                            self.notify("Bill permanently deleted", false);
                        }
                        Err(e) => self.notify(format!("Delete failed: {e}"), true),
                    }
                }
            }
            TradeViewAction::SaveThermalEscpos(t) => {
                let Some(ref snap) = self.snapshot else {
                    return;
                };
                let tw = ThermalWidth::from_mm(self.config.thermal_width_mm);
                let bytes = render_trade_escpos(&snap.firm, &t, tw);
                let name = format!("{}-thermal.bin", t.display_number());
                self.send_thermal_escpos(&name, &bytes);
            }
            TradeViewAction::SaveTradePdf(t) => {
                let Some(ref snap) = self.snapshot else {
                    return;
                };
                let bytes = render_trade_pdf(&snap.firm, &t, PageSize::A4);
                let name = format!("{}.pdf", t.display_number());
                self.save_bytes_dialog(&name, &bytes, "PDF Document", "pdf");
            }
            TradeViewAction::PrintTradePdf(t) => {
                let Some(ref snap) = self.snapshot else {
                    return;
                };
                let bytes = render_trade_pdf(&snap.firm, &t, PageSize::A5);
                let name = format!("{}-print.pdf", t.display_number());
                self.print_pdf_bytes(&name, &bytes);
            }
            TradeViewAction::ShareWhatsApp(t) => {
                self.share_trade_whatsapp(&t);
            }
            TradeViewAction::ExportCsv(rows) => {
                let kind = match section {
                    TradeSection::Purchase => "purchases",
                    TradeSection::Sale => "sales",
                };
                let bytes = export_trades_csv(&rows);
                let name = format!("{kind}-{}.csv", self.selected_date.format("%Y-%m-%d"));
                self.save_bytes_dialog(&name, &bytes, "CSV Spreadsheet", "csv");
            }
        }
    }

    fn post_single_voucher(
        &mut self,
        section: VoucherSection,
        mut req: counts_core::NewVoucherRequest,
        print_after: bool,
    ) {
        if !self.require_write() {
            return;
        }
        req.created_by = self.current_actor();
        req.workstation = Some(self.config.workstation_label.clone());
        let res = self.backend.as_mut().map(|b| b.post_voucher(req));
        if let Some(res) = res {
            match res {
                Ok(v) => {
                    match section {
                        VoucherSection::Receipts => self.receipts_state.clear_entry(),
                        VoucherSection::Payments => self.payments_state.clear_entry(),
                    }
                    self.refresh_snapshot();
                    self.notify(
                        format!("Posted {} (updated ledger)", v.display_number()),
                        false,
                    );
                    if print_after && let Some(ref snap) = self.snapshot {
                        let bytes = render_voucher_pdf(&snap.firm, &v, PageSize::A5);
                        let name = format!("{}-print.pdf", v.display_number());
                        self.print_pdf_bytes(&name, &bytes);
                    }
                }
                Err(e) => match section {
                    VoucherSection::Receipts => {
                        self.receipts_state.form_error = Some(e.to_string())
                    }
                    VoucherSection::Payments => {
                        self.payments_state.form_error = Some(e.to_string())
                    }
                },
            }
        }
    }

    fn post_single_trade(
        &mut self,
        section: TradeSection,
        mut req: counts_core::NewTradeRequest,
        after: TradeAfterPost,
    ) {
        if !self.require_write() {
            return;
        }
        req.created_by = self.current_actor();
        req.workstation = Some(self.config.workstation_label.clone());
        let res = self.backend.as_mut().map(|b| b.post_trade(req));
        if let Some(res) = res {
            match res {
                Ok(trade) => {
                    match section {
                        TradeSection::Purchase => self.purchase_state.clear_single(),
                        TradeSection::Sale => self.sale_state.clear_single(),
                    }
                    self.refresh_snapshot();
                    self.notify(
                        format!("Posted {} (updated ledger)", trade.display_number()),
                        false,
                    );
                    match after {
                        TradeAfterPost::None => {}
                        TradeAfterPost::Print => {
                            if let Some(ref snap) = self.snapshot {
                                let bytes = render_trade_pdf(&snap.firm, &trade, PageSize::A5);
                                let name = format!("{}-print.pdf", trade.display_number());
                                self.print_pdf_bytes(&name, &bytes);
                            }
                        }
                        TradeAfterPost::WhatsApp => self.share_trade_whatsapp(&trade),
                    }
                }
                Err(e) => match section {
                    TradeSection::Purchase => {
                        self.purchase_state.form_error = Some(e.to_string())
                    }
                    TradeSection::Sale => {
                        self.sale_state.form_error = Some(e.to_string())
                    }
                },
            }
        }
    }

    fn share_trade_whatsapp(&mut self, t: &Trade) {
        let Some(ref snap) = self.snapshot else {
            return;
        };
        let bytes = render_trade_pdf(&snap.firm, t, PageSize::A4);
        let default_name = format!("{}.pdf", t.display_number());
        let saved_path = rfd::FileDialog::new()
            .set_file_name(&default_name)
            .add_filter("PDF Document", &["pdf"])
            .save_file()
            .or_else(|| {
                let home = std::env::var_os("HOME")
                    .or_else(|| std::env::var_os("USERPROFILE"))
                    .map(std::path::PathBuf::from);
                let base = home
                    .map(|h| h.join("Downloads"))
                    .filter(|d| d.is_dir())
                    .unwrap_or_else(std::env::temp_dir);
                Some(base.join(&default_name))
            });
        let Some(path) = saved_path else {
            return;
        };
        if let Err(e) = fs::write(&path, &bytes) {
            self.notify(format!("Failed to save invoice PDF: {e}"), true);
            return;
        }
        let pid = t.buyer_party_id.or(t.seller_party_id);
        let phone = pid
            .and_then(|id| snap.parties.iter().find(|p| p.id == id))
            .and_then(|p| p.phone.as_deref())
            .unwrap_or("");
        let party_label = t
            .buyer_name
            .as_deref()
            .or(t.seller_name.as_deref())
            .unwrap_or("Party");
        let totals = t.totals();
        let items_preview: String = t
            .lines
            .iter()
            .take(4)
            .map(|l| format!("{} ({} pkg)", l.commodity_name, l.bags_or_crates))
            .collect::<Vec<_>>()
            .join(", ");
        let message = format!(
            "{} — {} ({})\nDate: {}\nParty: {}\nItems: {}\nNet Amount: {}\n(Invoice PDF: {})",
            snap.firm.name,
            t.trade_mode.label(),
            t.display_number(),
            t.trade_date.format("%d-%m-%Y"),
            party_label,
            items_preview,
            counts_core::format_inr(totals.net_amount),
            path.file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(&default_name),
        );
        let url = whatsapp_ledger_url(phone, &message);
        open_url(&url);
        self.notify(
            format!(
                "Saved {} — WhatsApp opened! Attach this invoice PDF in chat.",
                path.display()
            ),
            false,
        );
    }

    pub(super) fn handle_journal_action(&mut self, action: JournalAction) {
        let actor = self.current_actor();
        let ws = self.config.workstation_label.clone();
        match action {
            JournalAction::None => {}
            JournalAction::ChangeDateRange { from, to } => {
                self.journal_state.from_date = from;
                self.journal_state.to_date = to;
                self.refresh_journals();
            }
            JournalAction::Refresh => {
                self.refresh_snapshot();
                self.notify("Journal refreshed", false);
            }
            JournalAction::PostJournal(mut req) => {
                if !self.require_write() {
                    return;
                }
                req.created_by = actor;
                req.workstation = Some(ws);
                if let Some(ref mut backend) = self.backend {
                    match backend.post_manual_journal(req) {
                        Ok(v) => {
                            self.journal_state.clear_entry();
                            self.refresh_snapshot();
                            self.notify(
                                format!("Posted manual journal {}", v.display_number()),
                                false,
                            );
                        }
                        Err(e) => self.journal_state.form_error = Some(e.to_string()),
                    }
                }
            }
            JournalAction::VoidVoucher { voucher_id, reason } => {
                if !self.require_write() {
                    return;
                }
                if let Some(ref mut backend) = self.backend {
                    match backend.void_voucher(voucher_id, &reason, &actor, Some(&ws)) {
                        Ok(()) => {
                            self.refresh_snapshot();
                            self.notify("Journal voided and reversed", false);
                        }
                        Err(e) => self.notify(format!("Void failed: {e}"), true),
                    }
                }
            }
            JournalAction::SaveVoucherPdf(v) => {
                let Some(ref snap) = self.snapshot else {
                    return;
                };
                let bytes = render_voucher_pdf(&snap.firm, &v, PageSize::A4);
                let name = format!("{}.pdf", v.display_number());
                self.save_bytes_dialog(&name, &bytes, "PDF Document", "pdf");
            }
            JournalAction::PrintVoucherPdf(v) => {
                let Some(ref snap) = self.snapshot else {
                    return;
                };
                let bytes = render_voucher_pdf(&snap.firm, &v, PageSize::A5);
                let name = format!("{}-print.pdf", v.display_number());
                self.print_pdf_bytes(&name, &bytes);
            }
        }
    }

    pub(super) fn refresh_storage(&mut self) {
        let Some(ref backend) = self.backend else {
            return;
        };
        match backend.list_storage_lots() {
            Ok((lots, movements)) => {
                self.storage_lots = lots;
                self.storage_movements = movements;
            }
            Err(e) => self.notify(format!("Failed to load storage lots: {e}"), true),
        }
    }

    pub(super) fn handle_storage_action(&mut self, action: StorageAction) {
        let actor = self.current_actor();
        let ws = self.config.workstation_label.clone();
        match action {
            StorageAction::None => {}
            StorageAction::Refresh => {
                self.refresh_storage();
                self.notify("Cold Store & Godown refreshed", false);
            }
            StorageAction::CreateLot(req) => {
                if !self.require_write() {
                    return;
                }
                if let Some(ref mut backend) = self.backend {
                    match backend.create_storage_lot(req, Some(&ws)) {
                        Ok(lot) => {
                            self.storage_state.clear_form();
                            self.refresh_storage();
                            self.notify(format!("Saved storage lot {}", lot.lot_no), false);
                        }
                        Err(e) => self.storage_state.form_error = Some(e.to_string()),
                    }
                }
            }
            StorageAction::DispatchLot(req) => {
                if !self.require_write() {
                    return;
                }
                if let Some(ref mut backend) = self.backend {
                    match backend.dispatch_storage_lot(req, Some(&ws)) {
                        Ok(()) => {
                            self.refresh_storage();
                            self.notify("Storage outward recorded", false);
                        }
                        Err(e) => self.notify(format!("Dispatch failed: {e}"), true),
                    }
                }
            }
            StorageAction::VoidLot(lot_id) => {
                if !self.require_write() {
                    return;
                }
                if let Some(ref mut backend) = self.backend {
                    match backend.void_storage_lot(lot_id, &actor, Some(&ws)) {
                        Ok(()) => {
                            self.refresh_storage();
                            self.notify("Storage lot voided", false);
                        }
                        Err(e) => self.notify(format!("Void failed: {e}"), true),
                    }
                }
            }
        }
    }
}
