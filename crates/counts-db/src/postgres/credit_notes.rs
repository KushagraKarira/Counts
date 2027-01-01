use super::*;

impl PostgresStore {
    pub async fn load_credit_notes_range(
        &self,
        from_date: NaiveDate,
        to_date: NaiveDate,
    ) -> Result<Vec<CreditNote>, DbError> {
        let rows = sqlx::query(
            r#"SELECT id, firm_id, note_no, note_prefix, note_date, note_type,
                      party_id, party_name_snap, original_trade_id, original_bill_no,
                      amount, reason, notes, voucher_id, status, void_reason,
                      created_by, workstation, created_at
               FROM credit_notes
               WHERE firm_id = $1 AND note_date BETWEEN $2 AND $3
               ORDER BY note_date DESC, created_at DESC, note_no DESC"#,
        )
        .bind(self.firm_id)
        .bind(from_date)
        .bind(to_date)
        .fetch_all(&self.pool)
        .await?;

        Ok(rows
            .into_iter()
            .map(|r| CreditNote {
                id: r.get("id"),
                firm_id: r.get("firm_id"),
                note_no: r.get("note_no"),
                note_prefix: r.get("note_prefix"),
                note_date: r.get("note_date"),
                note_type: CreditNoteType::from_db(r.get::<String, _>("note_type").as_str()),
                party_id: r.get("party_id"),
                party_name: r.get("party_name_snap"),
                original_trade_id: r.get("original_trade_id"),
                original_bill_no: r.get("original_bill_no"),
                amount: r.get("amount"),
                reason: r.get("reason"),
                notes: r.get("notes"),
                voucher_id: r.get("voucher_id"),
                status: CreditNoteStatus::from_db(r.get::<String, _>("status").as_str()),
                void_reason: r.get("void_reason"),
                created_by: r.get("created_by"),
                workstation: r.get("workstation"),
                created_at: r.get("created_at"),
            })
            .collect())
    }

    pub async fn post_credit_note(
        &self,
        req: NewCreditNoteRequest,
    ) -> Result<CreditNote, DbError> {
        let amt = req.amount.round_dp(2);
        if amt <= Decimal::ZERO {
            return Err(DbError::Core(counts_core::CoreError::NonPositiveAmount));
        }

        let accounts = self.fetch_accounts().await?;
        let find_acc = |subtype: AccountSubtype| -> Result<Uuid, DbError> {
            accounts
                .iter()
                .find(|a| a.subtype == subtype)
                .map(|a| a.id)
                .ok_or_else(|| {
                    DbError::NotFound(format!("Required system account '{subtype:?}' missing."))
                })
        };
        let sales_acc = find_acc(AccountSubtype::TradingSales)?;
        let recv_acc = find_acc(AccountSubtype::Receivable)?;
        let pur_acc = find_acc(AccountSubtype::TradingPurchase)?;
        let pay_acc = find_acc(AccountSubtype::Payable)?;

        let prefix = req.note_type.prefix();
        let voucher_id = Uuid::new_v4();
        let entries =
            build_credit_note_entries(voucher_id, &req, sales_acc, recv_acc, pur_acc, pay_acc)?;

        let mut tx = self.pool.begin().await?;
        self.assert_date_in_open_fy(&mut tx, req.note_date).await?;
        self.advisory_lock_seq(&mut tx, &format!("credit_note:{prefix}"))
            .await?;
        self.advisory_lock_seq(&mut tx, &format!("voucher:{prefix}"))
            .await?;
        let next_no: i64 = sqlx::query_scalar(
            r#"SELECT COALESCE(MAX(note_no), 0) + 1
               FROM credit_notes
               WHERE firm_id = $1 AND note_prefix = $2"#,
        )
        .bind(self.firm_id)
        .bind(prefix)
        .fetch_one(&mut *tx)
        .await?;

        let next_vno: i64 = sqlx::query_scalar(
            r#"SELECT COALESCE(MAX(voucher_no), 0) + 1
               FROM vouchers
               WHERE firm_id = $1 AND voucher_prefix = $2"#,
        )
        .bind(self.firm_id)
        .bind(prefix)
        .fetch_one(&mut *tx)
        .await?;

        let mut resolved_bill_no = req
            .original_bill_no
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);

        let side = req.note_type.bill_side();
        if let Some(tid) = req.original_trade_id {
            let trow = sqlx::query(
                r#"SELECT bill_prefix, bill_no, trade_mode, seller_party_id, buyer_party_id, gross_amount, status
                   FROM trades
                   WHERE id = $1 AND firm_id = $2
                   FOR UPDATE"#,
            )
            .bind(tid)
            .bind(self.firm_id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or_else(|| DbError::NotFound("Referenced bill not found.".into()))?;

            let status: String = trow.get("status");
            if status != "posted" {
                return Err(DbError::Core(counts_core::CoreError::InvalidVoucher(
                    "Cannot link a credit/debit note to a voided bill.".into(),
                )));
            }
            let mode = TradeMode::from_db(trow.get::<String, _>("trade_mode").as_str());
            let seller_id: Option<Uuid> = trow.get("seller_party_id");
            let buyer_id: Option<Uuid> = trow.get("buyer_party_id");
            let gross: Decimal = trow.get("gross_amount");
            let bp: String = trow.get("bill_prefix");
            let bn: i64 = trow.get("bill_no");
            resolved_bill_no = Some(format!("{bp}-{bn:05}"));

            let ch_rows =
                sqlx::query("SELECT label, side, amount FROM trade_charges WHERE trade_id = $1")
                    .bind(tid)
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
                    if buyer_id == Some(req.party_id) =>
                {
                    totals.buyer_net
                }
                (TradeMode::DirectPurchase | TradeMode::CommissionAgency, BillSide::Payable)
                    if seller_id == Some(req.party_id) =>
                {
                    totals.seller_net
                }
                _ => {
                    return Err(DbError::Core(counts_core::CoreError::InvalidVoucher(
                        "Selected bill does not belong to this party / note side.".into(),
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
            .bind(tid)
            .bind(side.as_str())
            .fetch_one(&mut *tx)
            .await?;

            let remaining = (bill_amt - already_alloc).round_dp(2);
            if amt > remaining {
                return Err(DbError::Core(counts_core::CoreError::InvalidVoucher(
                    format!(
                        "Note amount {} exceeds remaining bill balance {}. Leave Original Bill blank for an on-account adjustment.",
                        counts_core::format_inr(amt),
                        counts_core::format_inr(remaining.max(Decimal::ZERO))
                    ),
                )));
            }
        }

        let now = Utc::now();
        let narration = {
            let base = req.note_type.label();
            let reason = req.reason.trim();
            match (&resolved_bill_no, reason.is_empty()) {
                (Some(bn), false) => format!("{base} — {bn} ({reason})"),
                (Some(bn), true) => format!("{base} — {bn}"),
                (None, false) => format!("{base} — {reason}"),
                (None, true) => base.to_string(),
            }
        };

        sqlx::query(
            r#"INSERT INTO vouchers (
                   id, firm_id, voucher_no, voucher_prefix, voucher_date, voucher_type,
                   payment_mode, party_id, party_name_snap, amount, reference_no,
                   narration, notes, status, created_by, workstation, created_at
               ) VALUES (
                   $1, $2, $3, $4, $5, 'journal',
                   'mixed', $6, $7, $8, $9,
                   $10, $11, 'posted', $12, $13, $14
               )"#,
        )
        .bind(voucher_id)
        .bind(self.firm_id)
        .bind(next_vno)
        .bind(prefix)
        .bind(req.note_date)
        .bind(req.party_id)
        .bind(&req.party_name)
        .bind(amt)
        .bind(resolved_bill_no.as_deref())
        .bind(&narration)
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

        if let Some(tid) = req.original_trade_id {
            sqlx::query(
                r#"INSERT INTO voucher_bill_allocations (
                       id, firm_id, voucher_id, trade_id, party_id, side, amount
                   ) VALUES ($1, $2, $3, $4, $5, $6, $7)"#,
            )
            .bind(Uuid::new_v4())
            .bind(self.firm_id)
            .bind(voucher_id)
            .bind(tid)
            .bind(req.party_id)
            .bind(side.as_str())
            .bind(amt)
            .execute(&mut *tx)
            .await?;
        }

        let note_id = Uuid::new_v4();
        sqlx::query(
            r#"INSERT INTO credit_notes (
                   id, firm_id, note_no, note_prefix, note_date, note_type,
                   party_id, party_name_snap, original_trade_id, original_bill_no,
                   amount, reason, notes, voucher_id, status, created_by, workstation, created_at
               ) VALUES (
                   $1, $2, $3, $4, $5, $6,
                   $7, $8, $9, $10,
                   $11, $12, $13, $14, 'posted', $15, $16, $17
               )"#,
        )
        .bind(note_id)
        .bind(self.firm_id)
        .bind(next_no)
        .bind(prefix)
        .bind(req.note_date)
        .bind(req.note_type.as_str())
        .bind(req.party_id)
        .bind(&req.party_name)
        .bind(req.original_trade_id)
        .bind(resolved_bill_no.as_deref())
        .bind(amt)
        .bind(req.reason.trim())
        .bind(req.notes.trim())
        .bind(voucher_id)
        .bind(&req.created_by)
        .bind(req.workstation.as_deref())
        .bind(now)
        .execute(&mut *tx)
        .await?;

        sqlx::query(
            r#"INSERT INTO audit_log (firm_id, entity_type, entity_id, action, actor, workstation, details)
               VALUES ($1, 'credit_note', $2, 'create', $3, $4, $5)"#,
        )
        .bind(self.firm_id)
        .bind(note_id)
        .bind(&req.created_by)
        .bind(req.workstation.as_deref())
        .bind(serde_json::json!({
            "note_no": format!("{prefix}-{next_no:05}"),
            "type": req.note_type.as_str(),
            "amount": amt.to_string(),
            "bill": resolved_bill_no,
        }))
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;

        Ok(CreditNote {
            id: note_id,
            firm_id: self.firm_id,
            note_no: next_no,
            note_prefix: prefix.to_string(),
            note_date: req.note_date,
            note_type: req.note_type,
            party_id: req.party_id,
            party_name: req.party_name,
            original_trade_id: req.original_trade_id,
            original_bill_no: resolved_bill_no,
            amount: amt,
            reason: req.reason.trim().to_string(),
            notes: req.notes.trim().to_string(),
            voucher_id: Some(voucher_id),
            status: CreditNoteStatus::Posted,
            void_reason: None,
            created_by: req.created_by,
            workstation: req.workstation,
            created_at: now,
        })
    }

    pub async fn void_credit_note(
        &self,
        note_id: Uuid,
        reason: &str,
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<(), DbError> {
        let mut tx = self.pool.begin().await?;
        let Some(n_date) = sqlx::query_scalar::<_, NaiveDate>(
            r#"SELECT note_date FROM credit_notes WHERE id = $1 AND firm_id = $2 AND status = 'posted'"#,
        )
        .bind(note_id)
        .bind(self.firm_id)
        .fetch_optional(&mut *tx)
        .await?
        else {
            return Err(DbError::NotFound("Posted credit/debit note not found".into()));
        };
        self.assert_date_in_open_fy(&mut tx, n_date).await?;

        let row: Option<Option<Uuid>> = sqlx::query_scalar(
            r#"UPDATE credit_notes
               SET status = 'voided', void_reason = $3
               WHERE id = $1 AND firm_id = $2 AND status = 'posted'
               RETURNING voucher_id"#,
        )
        .bind(note_id)
        .bind(self.firm_id)
        .bind(reason.trim())
        .fetch_optional(&mut *tx)
        .await?;

        let Some(maybe_vid) = row else {
            return Err(DbError::NotFound("Posted credit/debit note not found".into()));
        };

        if let Some(vid) = maybe_vid {
            sqlx::query(
                r#"UPDATE vouchers SET status = 'voided', void_reason = $3, updated_at = now()
                   WHERE id = $1 AND firm_id = $2"#,
            )
            .bind(vid)
            .bind(self.firm_id)
            .bind(reason.trim())
            .execute(&mut *tx)
            .await?;
        }

        sqlx::query(
            r#"INSERT INTO audit_log (firm_id, entity_type, entity_id, action, actor, workstation, details)
               VALUES ($1, 'credit_note', $2, 'void', $3, $4, $5)"#,
        )
        .bind(self.firm_id)
        .bind(note_id)
        .bind(actor)
        .bind(workstation)
        .bind(serde_json::json!({ "reason": reason.trim() }))
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;
        Ok(())
    }

}
