use super::*;

impl CountsApp {
    pub(super) fn poll_print(&mut self) {
        let done = self.pending_print.as_ref().and_then(|rx| match rx.try_recv() {
            Ok(res) => Some(Some(res)),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some(None),
        });
        if let Some(outcome) = done {
            self.pending_print = None;
            match outcome {
                Some(Ok(msg)) => self.notify(msg, false),
                Some(Err(err)) => self.notify(err, true),
                None => self.notify("Print job exited unexpectedly.", true),
            }
        }
    }

    pub(super) fn poll_live_updates(&mut self, ctx: &egui::Context) {
        let mut got_change = false;
        if let Some(ref rx) = self.live_rx {
            while let Ok(payload) = rx.try_recv() {
                let tbl = payload.trim();
                if !tbl.is_empty() {
                    self.live_dirty_tables.insert(tbl.to_string());
                    got_change = true;
                }
            }
        }
        if got_change && self.current_user.is_some() {
            self.live_last_event = Some(Instant::now());
            ctx.request_repaint_after(Duration::from_millis(420));
        }

        if !self.live_dirty_tables.is_empty()
            && self.current_user.is_some()
            && let Some(last_ev) = self.live_last_event
        {
            let now = Instant::now();
            let debounced = now.duration_since(last_ev) >= Duration::from_millis(400);
            let cooled = self
                .live_last_refresh
                .is_none_or(|t| now.duration_since(t) >= Duration::from_millis(800));
            if debounced && cooled {
                let tables = std::mem::take(&mut self.live_dirty_tables);
                self.live_last_refresh = Some(now);
                self.refresh_for_tables(&tables);
            } else {
                ctx.request_repaint_after(Duration::from_millis(200));
            }
        }

        self.poll_auto_backup(ctx);
    }

    pub(super) fn poll_auto_backup(&mut self, ctx: &egui::Context) {
        if !self.config.auto_backup_enabled || self.backend.is_none() || self.current_user.is_none()
        {
            return;
        }
        let now = Instant::now();
        if let Some(last_chk) = self.last_auto_backup_check
            && now.duration_since(last_chk) < Duration::from_secs(60)
        {
            return;
        }
        self.last_auto_backup_check = Some(now);
        ctx.request_repaint_after(Duration::from_secs(60));

        let dir = self.config.effective_backup_dir();
        let newest_age = std::fs::read_dir(&dir)
            .ok()
            .into_iter()
            .flatten()
            .filter_map(|e| e.ok())
            .filter(|e| {
                let name = e.file_name();
                let s = name.to_string_lossy();
                s.starts_with("counts-auto-") && s.ends_with(".json")
            })
            .filter_map(|e| e.metadata().ok().and_then(|m| m.modified().ok()))
            .filter_map(|mtime| mtime.elapsed().ok())
            .min();

        let due = match newest_age {
            Some(age) => age >= Duration::from_secs(3600),
            None => true,
        };
        if due {
            self.run_auto_backup_now(false);
        }
    }

    pub(super) fn run_auto_backup_now(&mut self, notify_user: bool) {
        let Some(ref backend) = self.backend else {
            return;
        };
        let bytes = match backend.export_firm_backup() {
            Ok(b) => b,
            Err(e) => {
                let msg = format!("Auto-backup failed: {e}");
                self.last_auto_backup_status = Some(msg.clone());
                if notify_user {
                    self.notify(msg, true);
                }
                return;
            }
        };
        let dir = self.config.effective_backup_dir();
        if let Err(e) = std::fs::create_dir_all(&dir) {
            let msg = format!("Could not create backup folder {}: {e}", dir.display());
            self.last_auto_backup_status = Some(msg.clone());
            if notify_user {
                self.notify(msg, true);
            }
            return;
        }
        let firm_slug = self
            .snapshot
            .as_ref()
            .map(|s| s.firm.name.as_str())
            .unwrap_or("firm")
            .to_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect::<String>();
        let stamp = Local::now().format("%Y%m%d-%H%M%S");
        let file_name = format!("counts-auto-{firm_slug}-{stamp}.json");
        let path = dir.join(&file_name);
        if let Err(e) = std::fs::write(&path, &bytes) {
            let msg = format!("Auto-backup write failed: {e}");
            self.last_auto_backup_status = Some(msg.clone());
            if notify_user {
                self.notify(msg, true);
            }
            return;
        }

        // Prune older auto-backups beyond configured retention count
        let keep = self.config.auto_backup_keep_count.max(1) as usize;
        if let Ok(entries) = std::fs::read_dir(&dir) {
            let mut auto_files: Vec<(std::time::SystemTime, std::path::PathBuf)> = entries
                .filter_map(|e| e.ok())
                .filter(|e| {
                    let s = e.file_name().to_string_lossy().to_string();
                    s.starts_with("counts-auto-") && s.ends_with(".json")
                })
                .filter_map(|e| {
                    let mtime = e.metadata().ok()?.modified().ok()?;
                    Some((mtime, e.path()))
                })
                .collect();
            auto_files.sort_by_key(|a| std::cmp::Reverse(a.0));
            for (_, old_path) in auto_files.into_iter().skip(keep) {
                let _ = std::fs::remove_file(old_path);
            }
        }

        let now = Local::now();
        self.last_auto_backup_at = Some(now);
        let status = format!("Last backup: {} ({file_name})", now.format("%d-%m-%Y %H:%M"));
        self.last_auto_backup_status = Some(status.clone());
        if notify_user {
            self.notify(format!("Backup saved to {}", path.display()), false);
        }
    }

    pub(super) fn refresh_for_tables(&mut self, tables: &HashSet<String>) {
        let has = |name: &str| tables.contains(name);
        let vouchers_changed = has("vouchers") || has("voucher_bill_allocations");
        let trades_changed = has("trades");
        let cn_changed = has("credit_notes");
        let disp_changed = has("dispatches");
        let crates_changed = has("crate_movements") || has("crate_types");
        let storage_changed = has("storage_lots") || has("storage_movements");
        let parties_changed = has("parties");
        let commodities_changed = has("commodities");
        let firms_changed = has("firms");
        let users_changed = has("users");

        let ledger_changed = vouchers_changed || trades_changed || cn_changed || disp_changed;
        let known_any = ledger_changed
            || crates_changed
            || storage_changed
            || parties_changed
            || commodities_changed
            || firms_changed
            || users_changed;
        if !known_any {
            // Unknown table payload: safely refresh everything.
            self.refresh_snapshot();
            return;
        }

        if ledger_changed || parties_changed || commodities_changed || firms_changed {
            self.refresh_daybook();
        }
        if vouchers_changed || trades_changed || cn_changed || disp_changed {
            self.refresh_receipts();
            self.refresh_payments();
            self.refresh_journals();
        }
        if trades_changed || cn_changed {
            self.refresh_purchases();
            self.refresh_sales();
            self.refresh_recent_trades();
        }
        if cn_changed || trades_changed {
            self.refresh_credit_notes();
        }
        if disp_changed || trades_changed {
            self.refresh_dispatches();
        }
        if storage_changed {
            self.refresh_storage();
        }
        if ledger_changed || parties_changed {
            self.refresh_parties();
            self.refresh_ageing();
        }
        if crates_changed || parties_changed {
            self.refresh_crates();
        }
        if (ledger_changed || parties_changed || commodities_changed) && self.can_view_mis() {
            self.refresh_mis();
        }
        if (ledger_changed || parties_changed) && self.can_view_reports() {
            self.refresh_day_summary();
            self.refresh_financials();
        }
        if users_changed && self.can_manage_staff() {
            self.refresh_users();
        }
        if (parties_changed || commodities_changed) && self.can_manage_masters() {
            self.refresh_masters();
        }
        if has("financial_years") || firms_changed {
            self.refresh_financial_years();
        }
    }

    pub(super) fn refresh_financial_years(&mut self) {
        let Some(ref backend) = self.backend else {
            return;
        };
        if let Ok(list) = backend.list_financial_years() {
            self.financial_years = list;
        }
    }

    pub(super) fn refresh_daybook(&mut self) {
        let Some(ref backend) = self.backend else {
            return;
        };
        match backend.load_daybook(self.selected_date) {
            Ok(snap) => {
                self.settings_firm_draft = Some(snap.firm.clone());
                self.snapshot = Some(snap);
            }
            Err(e) => self.notify(format!("Failed to load firm data: {e}"), true),
        }
    }

    pub(super) fn refresh_recent_trades(&mut self) {
        let Some(ref backend) = self.backend else {
            return;
        };
        let bill_from = self.selected_date - chrono::Duration::days(180);
        if let Ok(trades) = backend.load_trades_range(bill_from, self.selected_date) {
            self.recent_trades = trades;
        }
    }

    pub(super) fn refresh_snapshot(&mut self) {
        if self.backend.is_none() {
            return;
        }
        self.refresh_daybook();
        self.refresh_receipts();
        self.refresh_payments();
        self.refresh_purchases();
        self.refresh_sales();
        self.refresh_recent_trades();
        self.refresh_credit_notes();
        self.refresh_dispatches();
        self.refresh_journals();
        self.refresh_parties();
        self.refresh_ageing();
        self.refresh_crates();
        self.refresh_storage();
        self.refresh_financial_years();
        self.refresh_narration_presets();
        if self.can_view_mis() {
            self.refresh_mis();
        }
        if self.can_view_reports() {
            self.refresh_day_summary();
            self.refresh_financials();
        }
        if self.can_manage_staff() {
            self.refresh_users();
        }
        if self.can_manage_masters() {
            self.refresh_masters();
        }
    }

    pub(super) fn send_thermal_escpos(&mut self, fallback_filename: &str, bytes: &[u8]) {
        let transport = match self.config.printer_mode {
            PrinterMode::SystemQueue => ThermalTransport::SystemQueue,
            PrinterMode::DevicePath => ThermalTransport::DevicePath,
            PrinterMode::RawTcp => ThermalTransport::RawTcp,
            PrinterMode::SaveFile => {
                self.save_bytes_dialog(fallback_filename, bytes, "ESC/POS Thermal Slip", "bin");
                return;
            }
        };
        if self.pending_print.is_some() {
            self.notify("Another thermal print job is still sending...", true);
            return;
        }
        let target = self.config.default_printer_target.clone();
        let copies = self.config.printer_copies;
        let auto_cut = self.config.printer_auto_cut;
        let data = bytes.to_vec();
        let ctx = self.egui_ctx.clone();
        let (tx, rx) = mpsc::channel();
        self.pending_print = Some(rx);
        self.notify("Sending to thermal printer...", false);
        thread::spawn(move || {
            let res = send_escpos_raw(transport, &target, &data, copies, auto_cut);
            let _ = tx.send(res);
            ctx.request_repaint();
        });
    }

}
