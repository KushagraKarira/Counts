use super::*;

impl PostgresStore {
    pub async fn load_daybook(&self, date: NaiveDate) -> Result<DaybookSnapshot, DbError> {
        let firm = self.fetch_firm().await?;
        let accounts = self.fetch_accounts().await?;
        let parties = self.fetch_parties().await?;
        let commodities = self.list_commodities(false).await?;
        let opening_balance = self.compute_opening_cash_bank_balance(date).await?;
        let vouchers = self.fetch_vouchers_for_date(date).await?;
        let mut summary = summarize_daybook(opening_balance, &vouchers);

        // Keep today's Closing Cash/Bank exactly equal to tomorrow's Opening Cash/Bank
        // by accounting for cash/bank/UPI legs posted via Journal vouchers (e.g. dispatch driver advances).
        let journal_cash_bank: Vec<(String, Decimal)> = sqlx::query_as(
            r#"SELECT a.subtype, COALESCE(SUM(ve.debit - ve.credit), 0)
               FROM voucher_entries ve
               INNER JOIN vouchers v ON v.id = ve.voucher_id
               INNER JOIN accounts a ON a.id = ve.account_id
               WHERE v.firm_id = $1
                 AND v.status = 'posted'
                 AND v.voucher_date = $2
                 AND v.voucher_type = 'journal'
                 AND a.subtype IN ('cash', 'bank', 'upi')
               GROUP BY a.subtype"#,
        )
        .bind(self.firm_id)
        .bind(date)
        .fetch_all(&self.pool)
        .await?;

        for (subtype, net) in journal_cash_bank {
            if net.is_zero() {
                continue;
            }
            match subtype.as_str() {
                "cash" => summary.cash_net += net,
                "upi" => summary.upi_net += net,
                "bank" => summary.bank_net += net,
                _ => {}
            }
            if net > Decimal::ZERO {
                summary.total_receipts += net;
            } else {
                summary.total_payments += -net;
            }
            summary.closing_balance += net;
        }
        summary.total_receipts = summary.total_receipts.round_dp(2);
        summary.total_payments = summary.total_payments.round_dp(2);
        summary.cash_net = summary.cash_net.round_dp(2);
        summary.upi_net = summary.upi_net.round_dp(2);
        summary.bank_net = summary.bank_net.round_dp(2);
        summary.closing_balance = summary.closing_balance.round_dp(2);

        Ok(DaybookSnapshot {
            date,
            firm,
            accounts,
            parties,
            commodities,
            vouchers,
            summary,
        })
    }


    pub async fn post_voucher(&self, req: NewVoucherRequest) -> Result<Voucher, DbError> {
        let voucher_id = Uuid::new_v4();
        let entries = build_balanced_entries(voucher_id, &req)?;
        validate_bill_allocations(req.amount, &req.allocations)?;
        let prefix = req.voucher_type.prefix();

        let alloc_side = if !req.allocations.is_empty() {
            match req.voucher_type {
                VoucherType::Receipt => Some(BillSide::Receivable),
                VoucherType::Payment | VoucherType::AdvanceUdhaar => Some(BillSide::Payable),
                _ => {
                    return Err(DbError::Core(counts_core::CoreError::InvalidVoucher(
                        "Bill allocations are only supported on Receipts and Payments.".into(),
                    )));
                }
            }
        } else {
            None
        };
        if alloc_side.is_some() && req.party_id.is_none() {
            return Err(DbError::Core(counts_core::CoreError::InvalidVoucher(
                "Select a party before allocating to bills.".into(),
            )));
        }

        let mut tx = self.pool.begin().await?;
        self.assert_date_in_open_fy(&mut tx, req.voucher_date)
            .await?;
        self.advisory_lock_seq(&mut tx, &format!("voucher:{prefix}"))
            .await?;

        let next_no: i64 = sqlx::query_scalar(
            r#"SELECT COALESCE(MAX(voucher_no), 0) + 1
               FROM vouchers
               WHERE firm_id = $1 AND voucher_prefix = $2"#,
        )
        .bind(self.firm_id)
        .bind(prefix)
        .fetch_one(&mut *tx)
        .await?;

        let now = Utc::now();
        sqlx::query(
            r#"INSERT INTO vouchers (
                   id, firm_id, voucher_no, voucher_prefix, voucher_date, voucher_type,
                   payment_mode, party_id, party_name_snap, amount, reference_no,
                   narration, notes, status, created_by, workstation, created_at
               ) VALUES (
                   $1, $2, $3, $4, $5, $6,
                   $7, $8, $9, $10, $11,
                   $12, $13, 'posted', $14, $15, $16
               )"#,
        )
        .bind(voucher_id)
        .bind(self.firm_id)
        .bind(next_no)
        .bind(prefix)
        .bind(req.voucher_date)
        .bind(req.voucher_type.as_str())
        .bind(req.payment_mode.as_str())
        .bind(req.party_id)
        .bind(req.party_name.as_deref())
        .bind(req.amount)
        .bind(req.reference_no.as_deref())
        .bind(req.narration.trim())
        .bind(req.notes.trim())
        .bind(&req.created_by)
        .bind(req.workstation.as_deref())
        .bind(now)
        .execute(&mut *tx)
        .await?;

        for entry in &entries {
            sqlx::query(
                r#"INSERT INTO voucher_entries (id, voucher_id, line_no, account_id, party_id, debit, credit, memo)
                   VALUES ($1, $2, $3, $4, $5, $6, $7, $8)"#,
            )
            .bind(entry.id)
            .bind(voucher_id)
            .bind(entry.line_no)
            .bind(entry.account_id)
            .bind(entry.party_id)
            .bind(entry.debit)
            .bind(entry.credit)
            .bind(entry.memo.as_deref())
            .execute(&mut *tx)
            .await?;
        }

        if let (Some(side), Some(party_id)) = (alloc_side, req.party_id) {
            for alloc in &req.allocations {
                let trow = sqlx::query(
                    r#"SELECT trade_mode, seller_party_id, buyer_party_id, gross_amount, status
                       FROM trades
                       WHERE id = $1 AND firm_id = $2
                       FOR UPDATE"#,
                )
                .bind(alloc.trade_id)
                .bind(self.firm_id)
                .fetch_optional(&mut *tx)
                .await?
                .ok_or_else(|| DbError::NotFound("Referenced bill not found.".into()))?;

                let status: String = trow.get("status");
                if status != "posted" {
                    return Err(DbError::Core(counts_core::CoreError::InvalidVoucher(
                        "Cannot allocate payment to a voided or draft bill.".into(),
                    )));
                }
                let mode = TradeMode::from_db(trow.get::<String, _>("trade_mode").as_str());
                let seller_id: Option<Uuid> = trow.get("seller_party_id");
                let buyer_id: Option<Uuid> = trow.get("buyer_party_id");
                let gross: Decimal = trow.get("gross_amount");

                let ch_rows = sqlx::query(
                    "SELECT label, side, amount FROM trade_charges WHERE trade_id = $1",
                )
                .bind(alloc.trade_id)
                .fetch_all(&mut *tx)
                .await?;
                let charges: Vec<TradeCharge> = ch_rows
                    .into_iter()
                    .map(|r| TradeCharge {
                        label: r.get("label"),
                        side: ChargeSide::from_db(r.get::<String, _>("side").as_str()),
                        amount: r.get("amount"),
                    })
                    .collect();
                let gross_line = TradeLine {
                    commodity_name: String::new(),
                    lot_no: None,
                    bags_or_crates: 0,
                    gross_weight: Decimal::ZERO,
                    tare_weight: Decimal::ZERO,
                    net_weight: Decimal::ZERO,
                    rate: Decimal::ZERO,
                    amount: gross,
                };
                let totals = counts_core::compute_trade_totals(mode, &[gross_line], &charges);

                let bill_amt = match (mode, side) {
                    (TradeMode::DirectSale | TradeMode::CommissionAgency, BillSide::Receivable)
                        if buyer_id == Some(party_id) =>
                    {
                        totals.buyer_net
                    }
                    (TradeMode::DirectPurchase | TradeMode::CommissionAgency, BillSide::Payable)
                        if seller_id == Some(party_id) =>
                    {
                        totals.seller_net
                    }
                    _ => {
                        return Err(DbError::Core(counts_core::CoreError::InvalidVoucher(
                            "Selected bill does not belong to this party / side.".into(),
                        )));
                    }
                };

                let already_alloc: Decimal = sqlx::query_scalar(
                    r#"SELECT COALESCE(SUM(a.amount), 0)
                       FROM voucher_bill_allocations a
                       JOIN vouchers v ON v.id = a.voucher_id
                       WHERE a.firm_id = $1 AND a.trade_id = $2 AND a.side = $3 AND v.status = 'posted'"#,
                )
                .bind(self.firm_id)
                .bind(alloc.trade_id)
                .bind(side.as_str())
                .fetch_one(&mut *tx)
                .await?;

                let remaining = (bill_amt - already_alloc).round_dp(2);
                let amt = alloc.amount.round_dp(2);
                if amt > remaining {
                    return Err(DbError::Core(counts_core::CoreError::InvalidVoucher(
                        format!(
                            "Allocation {} exceeds remaining bill balance {}.",
                            counts_core::format_inr(amt),
                            counts_core::format_inr(remaining.max(Decimal::ZERO))
                        ),
                    )));
                }

                sqlx::query(
                    r#"INSERT INTO voucher_bill_allocations (
                           id, firm_id, voucher_id, trade_id, party_id, side, amount
                       ) VALUES ($1, $2, $3, $4, $5, $6, $7)"#,
                )
                .bind(Uuid::new_v4())
                .bind(self.firm_id)
                .bind(voucher_id)
                .bind(alloc.trade_id)
                .bind(party_id)
                .bind(side.as_str())
                .bind(amt)
                .execute(&mut *tx)
                .await?;
            }
        }

        sqlx::query(
            r#"INSERT INTO audit_log (firm_id, entity_type, entity_id, action, actor, workstation, details)
               VALUES ($1, 'voucher', $2, 'create', $3, $4, $5)"#,
        )
        .bind(self.firm_id)
        .bind(voucher_id)
        .bind(&req.created_by)
        .bind(req.workstation.as_deref())
        .bind(serde_json::json!({
            "voucher_no": format!("{prefix}-{next_no:05}"),
            "amount": req.amount.to_string(),
            "type": req.voucher_type.as_str(),
            "allocations": req.allocations.len(),
        }))
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;

        Ok(Voucher {
            id: voucher_id,
            firm_id: self.firm_id,
            voucher_no: next_no,
            voucher_prefix: prefix.to_string(),
            voucher_date: req.voucher_date,
            voucher_type: req.voucher_type,
            payment_mode: req.payment_mode,
            party_id: req.party_id,
            party_name_snap: req.party_name,
            amount: req.amount,
            reference_no: req.reference_no,
            narration: req.narration.trim().to_string(),
            notes: req.notes.trim().to_string(),
            status: VoucherStatus::Posted,
            void_reason: None,
            created_by: req.created_by,
            workstation: req.workstation,
            created_at: now,
            entries,
        })
    }

    pub async fn post_manual_journal(&self, req: ManualJournalRequest) -> Result<Voucher, DbError> {
        let voucher_id = Uuid::new_v4();
        let (entries, amount) = build_manual_journal_entries(voucher_id, &req)?;
        let prefix = VoucherType::Journal.prefix();

        let mut tx = self.pool.begin().await?;
        self.assert_date_in_open_fy(&mut tx, req.voucher_date)
            .await?;
        self.advisory_lock_seq(&mut tx, &format!("voucher:{prefix}"))
            .await?;
        let next_no: i64 = sqlx::query_scalar(
            r#"SELECT COALESCE(MAX(voucher_no), 0) + 1
               FROM vouchers
               WHERE firm_id = $1 AND voucher_prefix = $2"#,
        )
        .bind(self.firm_id)
        .bind(prefix)
        .fetch_one(&mut *tx)
        .await?;

        let now = Utc::now();
        let first_party = entries.iter().find_map(|e| e.party_id);
        sqlx::query(
            r#"INSERT INTO vouchers (
                   id, firm_id, voucher_no, voucher_prefix, voucher_date, voucher_type,
                   payment_mode, party_id, party_name_snap, amount, reference_no,
                   narration, notes, status, created_by, workstation, created_at
               ) VALUES (
                   $1, $2, $3, $4, $5, 'journal',
                   'mixed', $6, NULL, $7, $8,
                   $9, $10, 'posted', $11, $12, $13
               )"#,
        )
        .bind(voucher_id)
        .bind(self.firm_id)
        .bind(next_no)
        .bind(prefix)
        .bind(req.voucher_date)
        .bind(first_party)
        .bind(amount)
        .bind(req.reference_no.as_deref())
        .bind(req.narration.trim())
        .bind(req.notes.trim())
        .bind(&req.created_by)
        .bind(req.workstation.as_deref())
        .bind(now)
        .execute(&mut *tx)
        .await?;

        for entry in &entries {
            sqlx::query(
                r#"INSERT INTO voucher_entries (id, voucher_id, line_no, account_id, party_id, debit, credit, memo)
                   VALUES ($1, $2, $3, $4, $5, $6, $7, $8)"#,
            )
            .bind(entry.id)
            .bind(voucher_id)
            .bind(entry.line_no)
            .bind(entry.account_id)
            .bind(entry.party_id)
            .bind(entry.debit)
            .bind(entry.credit)
            .bind(entry.memo.as_deref())
            .execute(&mut *tx)
            .await?;
        }

        sqlx::query(
            r#"INSERT INTO audit_log (firm_id, entity_type, entity_id, action, actor, workstation, details)
               VALUES ($1, 'journal', $2, 'create', $3, $4, $5)"#,
        )
        .bind(self.firm_id)
        .bind(voucher_id)
        .bind(&req.created_by)
        .bind(req.workstation.as_deref())
        .bind(serde_json::json!({
            "voucher_no": format!("{prefix}-{next_no:05}"),
            "amount": amount.to_string(),
            "lines": entries.len(),
        }))
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;

        Ok(Voucher {
            id: voucher_id,
            firm_id: self.firm_id,
            voucher_no: next_no,
            voucher_prefix: prefix.to_string(),
            voucher_date: req.voucher_date,
            voucher_type: VoucherType::Journal,
            payment_mode: PaymentMode::Mixed,
            party_id: first_party,
            party_name_snap: None,
            amount,
            reference_no: req.reference_no,
            narration: req.narration.trim().to_string(),
            notes: req.notes.trim().to_string(),
            status: VoucherStatus::Posted,
            void_reason: None,
            created_by: req.created_by,
            workstation: req.workstation,
            created_at: now,
            entries,
        })
    }

    pub async fn void_voucher(
        &self,
        voucher_id: Uuid,
        reason: &str,
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<(), DbError> {
        let mut tx = self.pool.begin().await?;
        let owned_by_trade: Option<i32> = sqlx::query_scalar(
            r#"SELECT 1 FROM trades WHERE firm_id = $1 AND voucher_id = $2 LIMIT 1"#,
        )
        .bind(self.firm_id)
        .bind(voucher_id)
        .fetch_optional(&mut *tx)
        .await?;
        if owned_by_trade.is_some() {
            return Err(DbError::Core(counts_core::CoreError::InvalidVoucher(
                "This voucher belongs to a Purchase/Sale bill. Void it from the Purchase or Sale screen.".into(),
            )));
        }
        let owned_by_cn: Option<i32> = sqlx::query_scalar(
            r#"SELECT 1 FROM credit_notes WHERE firm_id = $1 AND voucher_id = $2 LIMIT 1"#,
        )
        .bind(self.firm_id)
        .bind(voucher_id)
        .fetch_optional(&mut *tx)
        .await?;
        if owned_by_cn.is_some() {
            return Err(DbError::Core(counts_core::CoreError::InvalidVoucher(
                "This voucher belongs to a Credit/Debit Note. Void it from the Credit Notes screen.".into(),
            )));
        }
        let owned_by_dispatch: Option<i32> = sqlx::query_scalar(
            r#"SELECT 1 FROM dispatches WHERE firm_id = $1 AND voucher_id = $2 LIMIT 1"#,
        )
        .bind(self.firm_id)
        .bind(voucher_id)
        .fetch_optional(&mut *tx)
        .await?;
        if owned_by_dispatch.is_some() {
            return Err(DbError::Core(counts_core::CoreError::InvalidVoucher(
                "This voucher belongs to a Vehicle Dispatch. Void it from the Dispatch screen.".into(),
            )));
        }
        let Some(v_date) = sqlx::query_scalar::<_, NaiveDate>(
            r#"SELECT voucher_date FROM vouchers WHERE id = $1 AND firm_id = $2 AND status = 'posted'"#,
        )
        .bind(voucher_id)
        .bind(self.firm_id)
        .fetch_optional(&mut *tx)
        .await?
        else {
            return Err(DbError::NotFound("Posted voucher not found".into()));
        };
        self.assert_date_in_open_fy(&mut tx, v_date).await?;

        let updated = sqlx::query(
            r#"UPDATE vouchers
               SET status = 'voided', void_reason = $3, updated_at = now()
               WHERE id = $1 AND firm_id = $2 AND status = 'posted'"#,
        )
        .bind(voucher_id)
        .bind(self.firm_id)
        .bind(reason.trim())
        .execute(&mut *tx)
        .await?;

        if updated.rows_affected() == 0 {
            return Err(DbError::NotFound("Posted voucher not found".into()));
        }

        sqlx::query(
            r#"INSERT INTO audit_log (firm_id, entity_type, entity_id, action, actor, workstation, details)
               VALUES ($1, 'voucher', $2, 'void', $3, $4, $5)"#,
        )
        .bind(self.firm_id)
        .bind(voucher_id)
        .bind(actor)
        .bind(workstation)
        .bind(serde_json::json!({ "reason": reason.trim() }))
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;
        Ok(())
    }

    pub async fn delete_voucher(
        &self,
        voucher_id: Uuid,
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<(), DbError> {
        let mut tx = self.pool.begin().await?;
        let owned_by_trade: Option<i32> = sqlx::query_scalar(
            r#"SELECT 1 FROM trades WHERE firm_id = $1 AND voucher_id = $2 LIMIT 1"#,
        )
        .bind(self.firm_id)
        .bind(voucher_id)
        .fetch_optional(&mut *tx)
        .await?;
        if owned_by_trade.is_some() {
            return Err(DbError::Core(counts_core::CoreError::InvalidVoucher(
                "This voucher belongs to a Purchase/Sale bill. Delete it from the Purchase or Sale screen.".into(),
            )));
        }
        let owned_by_cn: Option<i32> = sqlx::query_scalar(
            r#"SELECT 1 FROM credit_notes WHERE firm_id = $1 AND voucher_id = $2 LIMIT 1"#,
        )
        .bind(self.firm_id)
        .bind(voucher_id)
        .fetch_optional(&mut *tx)
        .await?;
        if owned_by_cn.is_some() {
            return Err(DbError::Core(counts_core::CoreError::InvalidVoucher(
                "This voucher belongs to a Credit/Debit Note. Handle it from the Credit Notes screen.".into(),
            )));
        }
        let owned_by_dispatch: Option<i32> = sqlx::query_scalar(
            r#"SELECT 1 FROM dispatches WHERE firm_id = $1 AND voucher_id = $2 LIMIT 1"#,
        )
        .bind(self.firm_id)
        .bind(voucher_id)
        .fetch_optional(&mut *tx)
        .await?;
        if owned_by_dispatch.is_some() {
            return Err(DbError::Core(counts_core::CoreError::InvalidVoucher(
                "This voucher belongs to a Vehicle Dispatch. Handle it from the Dispatch screen.".into(),
            )));
        }

        let Some((v_prefix, v_no, v_date, amount, party_name)) = sqlx::query_as::<
            _,
            (String, i64, NaiveDate, Decimal, Option<String>),
        >(
            r#"SELECT voucher_prefix, voucher_no, voucher_date, amount, party_name_snap
               FROM vouchers
               WHERE id = $1 AND firm_id = $2"#,
        )
        .bind(voucher_id)
        .bind(self.firm_id)
        .fetch_optional(&mut *tx)
        .await?
        else {
            return Err(DbError::NotFound("Voucher not found".into()));
        };
        self.assert_date_in_open_fy(&mut tx, v_date).await?;

        let deleted = sqlx::query(r#"DELETE FROM vouchers WHERE id = $1 AND firm_id = $2"#)
            .bind(voucher_id)
            .bind(self.firm_id)
            .execute(&mut *tx)
            .await?;
        if deleted.rows_affected() == 0 {
            return Err(DbError::NotFound("Voucher not found".into()));
        }

        sqlx::query(
            r#"INSERT INTO audit_log (firm_id, entity_type, entity_id, action, actor, workstation, details)
               VALUES ($1, 'voucher', $2, 'delete', $3, $4, $5)"#,
        )
        .bind(self.firm_id)
        .bind(voucher_id)
        .bind(actor)
        .bind(workstation)
        .bind(serde_json::json!({
            "voucher_no": format!("{v_prefix}-{v_no:05}"),
            "date": v_date.to_string(),
            "amount": amount.to_string(),
            "party": party_name,
        }))
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;
        Ok(())
    }

    async fn compute_opening_cash_bank_balance(&self, date: NaiveDate) -> Result<Decimal, DbError> {
        let opening: Decimal = sqlx::query_scalar(
            r#"SELECT COALESCE(SUM(
                   CASE WHEN opening_side = 'dr' THEN opening_balance ELSE -opening_balance END
               ), 0)
               FROM accounts
               WHERE firm_id = $1 AND subtype IN ('cash', 'bank', 'upi')"#,
        )
        .bind(self.firm_id)
        .fetch_one(&self.pool)
        .await?;

        let prior_net: Decimal = sqlx::query_scalar(
            r#"SELECT COALESCE(SUM(ve.debit - ve.credit), 0)
               FROM voucher_entries ve
               INNER JOIN vouchers v ON v.id = ve.voucher_id
               INNER JOIN accounts a ON a.id = ve.account_id
               WHERE v.firm_id = $1
                 AND v.status = 'posted'
                 AND v.voucher_date < $2
                 AND a.subtype IN ('cash', 'bank', 'upi')"#,
        )
        .bind(self.firm_id)
        .bind(date)
        .fetch_one(&self.pool)
        .await?;

        Ok(opening + prior_net)
    }

    async fn fetch_vouchers_for_date(&self, date: NaiveDate) -> Result<Vec<Voucher>, DbError> {
        self.load_vouchers_range(
            &[
                VoucherType::Receipt,
                VoucherType::Payment,
                VoucherType::AdvanceUdhaar,
                VoucherType::Contra,
            ],
            date,
            date,
        )
        .await
    }

    pub async fn load_vouchers_range(
        &self,
        types: &[VoucherType],
        from_date: NaiveDate,
        to_date: NaiveDate,
    ) -> Result<Vec<Voucher>, DbError> {
        let type_strs: Vec<String> = types.iter().map(|t| t.as_str().to_string()).collect();
        let rows = sqlx::query(
            r#"SELECT id, firm_id, voucher_no, voucher_prefix, voucher_date, voucher_type,
                      payment_mode, party_id, party_name_snap, amount, reference_no,
                      narration, notes, status, void_reason, created_by, workstation, created_at
               FROM vouchers
               WHERE firm_id = $1
                 AND voucher_date >= $2
                 AND voucher_date <= $3
                 AND voucher_type = ANY($4)
               ORDER BY voucher_date DESC, created_at DESC, voucher_no DESC"#,
        )
        .bind(self.firm_id)
        .bind(from_date)
        .bind(to_date)
        .bind(&type_strs)
        .fetch_all(&self.pool)
        .await?;

        let voucher_ids: Vec<Uuid> = rows.iter().map(|r| r.get::<Uuid, _>("id")).collect();
        let mut entries_by_voucher: HashMap<Uuid, Vec<VoucherEntry>> = HashMap::new();
        if !voucher_ids.is_empty() {
            let entry_rows = sqlx::query(
                r#"SELECT id, voucher_id, line_no, account_id, party_id, debit, credit, memo
                   FROM voucher_entries
                   WHERE voucher_id = ANY($1)
                   ORDER BY voucher_id, line_no"#,
            )
            .bind(&voucher_ids)
            .fetch_all(&self.pool)
            .await?;
            for er in entry_rows {
                let vid: Uuid = er.get("voucher_id");
                entries_by_voucher.entry(vid).or_default().push(VoucherEntry {
                    id: er.get("id"),
                    voucher_id: vid,
                    line_no: er.get("line_no"),
                    account_id: er.get("account_id"),
                    party_id: er.get("party_id"),
                    debit: er.get("debit"),
                    credit: er.get("credit"),
                    memo: er.get("memo"),
                });
            }
        }

        let mut vouchers = Vec::with_capacity(rows.len());
        for r in rows {
            let id: Uuid = r.get("id");
            let entries = entries_by_voucher.remove(&id).unwrap_or_default();

            vouchers.push(Voucher {
                id,
                firm_id: r.get("firm_id"),
                voucher_no: r.get("voucher_no"),
                voucher_prefix: r.get("voucher_prefix"),
                voucher_date: r.get("voucher_date"),
                voucher_type: VoucherType::from_db(r.get::<String, _>("voucher_type").as_str()),
                payment_mode: PaymentMode::from_db(r.get::<String, _>("payment_mode").as_str()),
                party_id: r.get("party_id"),
                party_name_snap: r.get("party_name_snap"),
                amount: r.get("amount"),
                reference_no: r.get("reference_no"),
                narration: r.get("narration"),
                notes: r.get("notes"),
                status: VoucherStatus::from_db(r.get::<String, _>("status").as_str()),
                void_reason: r.get("void_reason"),
                created_by: r.get("created_by"),
                workstation: r.get("workstation"),
                created_at: r.get("created_at"),
                entries,
            });
        }

        Ok(vouchers)
    }

}

pub fn summarize_daybook(opening_balance: Decimal, vouchers: &[Voucher]) -> CashbookSummary {
    let mut s = CashbookSummary {
        opening_balance,
        ..Default::default()
    };

    for v in vouchers {
        if v.status == VoucherStatus::Voided {
            s.voided_count += 1;
            continue;
        }
        s.posted_count += 1;
        match v.voucher_type {
            VoucherType::Receipt => {
                s.total_receipts += v.amount;
                match v.payment_mode {
                    PaymentMode::Cash => s.cash_net += v.amount,
                    PaymentMode::Upi => s.upi_net += v.amount,
                    PaymentMode::BankTransfer | PaymentMode::Cheque => s.bank_net += v.amount,
                    PaymentMode::Mixed => {}
                }
            }
            VoucherType::Payment => {
                s.total_payments += v.amount;
                match v.payment_mode {
                    PaymentMode::Cash => s.cash_net -= v.amount,
                    PaymentMode::Upi => s.upi_net -= v.amount,
                    PaymentMode::BankTransfer | PaymentMode::Cheque => s.bank_net -= v.amount,
                    PaymentMode::Mixed => {}
                }
            }
            VoucherType::AdvanceUdhaar => {
                s.total_advances += v.amount;
                match v.payment_mode {
                    PaymentMode::Cash => s.cash_net -= v.amount,
                    PaymentMode::Upi => s.upi_net -= v.amount,
                    PaymentMode::BankTransfer | PaymentMode::Cheque => s.bank_net -= v.amount,
                    PaymentMode::Mixed => {}
                }
            }
            VoucherType::Contra | VoucherType::Journal => {}
        }
    }

    s.closing_balance = s.opening_balance + s.total_receipts - s.total_payments - s.total_advances;
    s
}

