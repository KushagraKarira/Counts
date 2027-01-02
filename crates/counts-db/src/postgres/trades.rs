use super::*;

impl PostgresStore {
    pub async fn load_trades(&self, date: NaiveDate) -> Result<Vec<Trade>, DbError> {
        self.load_trades_range(date, date).await
    }

    pub async fn load_trades_range(
        &self,
        from_date: NaiveDate,
        to_date: NaiveDate,
    ) -> Result<Vec<Trade>, DbError> {
        let rows = sqlx::query(
            r#"SELECT t.id, t.firm_id, t.bill_no, t.bill_prefix, t.trade_date, t.trade_mode,
                      t.seller_party_id, sp.name AS seller_name,
                      t.buyer_party_id, bp.name AS buyer_name,
                      t.gross_amount, t.total_charges, t.net_amount,
                      t.voucher_id, t.status, t.notes, t.created_at
               FROM trades t
               LEFT JOIN parties sp ON sp.id = t.seller_party_id
               LEFT JOIN parties bp ON bp.id = t.buyer_party_id
               WHERE t.firm_id = $1 AND t.trade_date >= $2 AND t.trade_date <= $3
               ORDER BY t.trade_date DESC, t.created_at DESC, t.bill_no DESC"#,
        )
        .bind(self.firm_id)
        .bind(from_date)
        .bind(to_date)
        .fetch_all(&self.pool)
        .await?;

        let trade_ids: Vec<Uuid> = rows.iter().map(|r| r.get::<Uuid, _>("id")).collect();
        let mut lines_by_trade: HashMap<Uuid, Vec<TradeLine>> = HashMap::new();
        let mut charges_by_trade: HashMap<Uuid, Vec<TradeCharge>> = HashMap::new();
        if !trade_ids.is_empty() {
            let line_rows = sqlx::query(
                r#"SELECT trade_id, commodity_name, lot_no, bags_or_crates, gross_weight,
                          tare_weight, net_weight, rate, amount
                   FROM trade_lines
                   WHERE trade_id = ANY($1)
                   ORDER BY trade_id, line_no"#,
            )
            .bind(&trade_ids)
            .fetch_all(&self.pool)
            .await?;
            for lr in line_rows {
                let tid: Uuid = lr.get("trade_id");
                lines_by_trade.entry(tid).or_default().push(TradeLine {
                    commodity_name: lr.get("commodity_name"),
                    lot_no: lr.get("lot_no"),
                    bags_or_crates: lr.get("bags_or_crates"),
                    gross_weight: lr.get("gross_weight"),
                    tare_weight: lr.get("tare_weight"),
                    net_weight: lr.get("net_weight"),
                    rate: lr.get("rate"),
                    amount: lr.get("amount"),
                });
            }

            let charge_rows = sqlx::query(
                r#"SELECT trade_id, label, side, amount
                   FROM trade_charges
                   WHERE trade_id = ANY($1)
                   ORDER BY trade_id, id"#,
            )
            .bind(&trade_ids)
            .fetch_all(&self.pool)
            .await?;
            for cr in charge_rows {
                let tid: Uuid = cr.get("trade_id");
                charges_by_trade.entry(tid).or_default().push(TradeCharge {
                    label: cr.get("label"),
                    side: ChargeSide::from_db(cr.get::<String, _>("side").as_str()),
                    amount: cr.get("amount"),
                });
            }
        }

        let mut trades = Vec::with_capacity(rows.len());
        for r in rows {
            let id: Uuid = r.get("id");
            let lines = lines_by_trade.remove(&id).unwrap_or_default();
            let charges = charges_by_trade.remove(&id).unwrap_or_default();

            trades.push(Trade {
                id,
                firm_id: r.get("firm_id"),
                bill_no: r.get("bill_no"),
                bill_prefix: r.get("bill_prefix"),
                trade_date: r.get("trade_date"),
                trade_mode: TradeMode::from_db(r.get::<String, _>("trade_mode").as_str()),
                seller_party_id: r.get("seller_party_id"),
                seller_name: r.get("seller_name"),
                buyer_party_id: r.get("buyer_party_id"),
                buyer_name: r.get("buyer_name"),
                gross_amount: r.get("gross_amount"),
                total_charges: r.get("total_charges"),
                net_amount: r.get("net_amount"),
                voucher_id: r.get("voucher_id"),
                status: TradeStatus::from_db(r.get::<String, _>("status").as_str()),
                notes: r.get("notes"),
                created_at: r.get("created_at"),
                lines,
                charges,
            });
        }

        Ok(trades)
    }

    pub async fn post_trade(&self, req: NewTradeRequest) -> Result<Trade, DbError> {
        let accounts = self.fetch_accounts().await?;
        let find = |st: AccountSubtype| {
            accounts
                .iter()
                .find(|a| a.subtype == st)
                .map(|a| a.id)
                .ok_or_else(|| DbError::NotFound(format!("System account '{st:?}' missing")))
        };
        let trade_accs = TradeAccounts {
            receivable_account_id: find(AccountSubtype::Receivable)?,
            payable_account_id: find(AccountSubtype::Payable)?,
            commission_account_id: find(AccountSubtype::CommissionIncome)?,
            sales_account_id: find(AccountSubtype::TradingSales)?,
            purchase_account_id: find(AccountSubtype::TradingPurchase)?,
        };

        let prefix = req.trade_mode.prefix();
        let mut tx = self.pool.begin().await?;
        self.assert_date_in_open_fy(&mut tx, req.trade_date)
            .await?;
        self.advisory_lock_seq(&mut tx, &format!("trade:{prefix}"))
            .await?;
        self.advisory_lock_seq(&mut tx, &format!("voucher:{prefix}"))
            .await?;

        let next_bill_no: i64 = sqlx::query_scalar(
            r#"SELECT COALESCE(MAX(bill_no), 0) + 1
               FROM trades WHERE firm_id = $1 AND bill_prefix = $2"#,
        )
        .bind(self.firm_id)
        .bind(prefix)
        .fetch_one(&mut *tx)
        .await?;

        let next_v_no: i64 = sqlx::query_scalar(
            r#"SELECT COALESCE(MAX(voucher_no), 0) + 1
               FROM vouchers WHERE firm_id = $1 AND voucher_prefix = $2"#,
        )
        .bind(self.firm_id)
        .bind(prefix)
        .fetch_one(&mut *tx)
        .await?;

        let bill_number = format!("{prefix}-{next_bill_no:05}");
        let (voucher, totals) =
            build_trade_voucher(self.firm_id, next_v_no, &bill_number, &req, trade_accs)?;

        // 1. Insert balanced Journal voucher
        sqlx::query(
            r#"INSERT INTO vouchers (
                   id, firm_id, voucher_no, voucher_prefix, voucher_date, voucher_type,
                   payment_mode, party_id, party_name_snap, amount, reference_no,
                   narration, status, created_by, workstation, created_at
               ) VALUES (
                   $1, $2, $3, $4, $5, $6,
                   $7, $8, $9, $10, $11,
                   $12, 'posted', $13, $14, $15
               )"#,
        )
        .bind(voucher.id)
        .bind(self.firm_id)
        .bind(voucher.voucher_no)
        .bind(&voucher.voucher_prefix)
        .bind(voucher.voucher_date)
        .bind(voucher.voucher_type.as_str())
        .bind(voucher.payment_mode.as_str())
        .bind(voucher.party_id)
        .bind(voucher.party_name_snap.as_deref())
        .bind(voucher.amount)
        .bind(voucher.reference_no.as_deref())
        .bind(&voucher.narration)
        .bind(&voucher.created_by)
        .bind(voucher.workstation.as_deref())
        .bind(voucher.created_at)
        .execute(&mut *tx)
        .await?;

        for entry in &voucher.entries {
            sqlx::query(
                r#"INSERT INTO voucher_entries (id, voucher_id, line_no, account_id, party_id, debit, credit, memo)
                   VALUES ($1, $2, $3, $4, $5, $6, $7, $8)"#,
            )
            .bind(entry.id)
            .bind(voucher.id)
            .bind(entry.line_no)
            .bind(entry.account_id)
            .bind(entry.party_id)
            .bind(entry.debit)
            .bind(entry.credit)
            .bind(entry.memo.as_deref())
            .execute(&mut *tx)
            .await?;
        }

        // 2. Insert trade header, lines, and charges
        let trade_id = Uuid::new_v4();
        let now = Utc::now();
        sqlx::query(
            r#"INSERT INTO trades (
                   id, firm_id, bill_no, bill_prefix, trade_date, trade_mode,
                   seller_party_id, buyer_party_id, gross_amount, total_charges, net_amount,
                   voucher_id, status, notes, created_at
               ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, 'posted', $13, $14)"#,
        )
        .bind(trade_id)
        .bind(self.firm_id)
        .bind(next_bill_no)
        .bind(prefix)
        .bind(req.trade_date)
        .bind(req.trade_mode.as_str())
        .bind(req.seller_party_id)
        .bind(req.buyer_party_id)
        .bind(totals.gross_amount)
        .bind(totals.total_charges)
        .bind(totals.net_amount)
        .bind(voucher.id)
        .bind(req.notes.as_deref())
        .bind(now)
        .execute(&mut *tx)
        .await?;

        for (i, line) in req.lines.iter().enumerate() {
            sqlx::query(
                r#"INSERT INTO trade_lines (
                       trade_id, line_no, commodity_name, lot_no, bags_or_crates,
                       gross_weight, tare_weight, net_weight, rate, amount
                   ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)"#,
            )
            .bind(trade_id)
            .bind((i + 1) as i32)
            .bind(line.commodity_name.trim())
            .bind(line.lot_no.as_deref())
            .bind(line.bags_or_crates)
            .bind(line.gross_weight)
            .bind(line.tare_weight)
            .bind(line.net_weight)
            .bind(line.rate)
            .bind(line.amount)
            .execute(&mut *tx)
            .await?;
        }

        for charge in &req.charges {
            sqlx::query(
                r#"INSERT INTO trade_charges (trade_id, label, side, amount)
                   VALUES ($1, $2, $3, $4)"#,
            )
            .bind(trade_id)
            .bind(charge.label.trim())
            .bind(charge.side.as_str())
            .bind(charge.amount)
            .execute(&mut *tx)
            .await?;
        }

        sqlx::query(
            r#"INSERT INTO audit_log (firm_id, entity_type, entity_id, action, actor, workstation, details)
               VALUES ($1, 'trade', $2, 'create', $3, $4, $5)"#,
        )
        .bind(self.firm_id)
        .bind(trade_id)
        .bind(&req.created_by)
        .bind(req.workstation.as_deref())
        .bind(serde_json::json!({
            "bill_no": bill_number,
            "mode": req.trade_mode.as_str(),
            "net_amount": totals.net_amount.to_string(),
        }))
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;

        Ok(Trade {
            id: trade_id,
            firm_id: self.firm_id,
            bill_no: next_bill_no,
            bill_prefix: prefix.to_string(),
            trade_date: req.trade_date,
            trade_mode: req.trade_mode,
            seller_party_id: req.seller_party_id,
            seller_name: req.seller_name,
            buyer_party_id: req.buyer_party_id,
            buyer_name: req.buyer_name,
            gross_amount: totals.gross_amount,
            total_charges: totals.total_charges,
            net_amount: totals.net_amount,
            voucher_id: Some(voucher.id),
            status: TradeStatus::Posted,
            notes: req.notes,
            created_at: now,
            lines: req.lines,
            charges: req.charges,
        })
    }

    pub async fn void_trade(
        &self,
        trade_id: Uuid,
        reason: &str,
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<(), DbError> {
        let mut tx = self.pool.begin().await?;
        let linked_cn: Option<(String, i64)> = sqlx::query_as(
            r#"SELECT note_prefix, note_no
               FROM credit_notes
               WHERE firm_id = $1 AND original_trade_id = $2 AND status = 'posted'
               LIMIT 1"#,
        )
        .bind(self.firm_id)
        .bind(trade_id)
        .fetch_optional(&mut *tx)
        .await?;
        if let Some((prefix, no)) = linked_cn {
            return Err(DbError::Core(counts_core::CoreError::InvalidVoucher(
                format!("Void credit/debit note {prefix}-{no:05} before voiding this trade."),
            )));
        }
        let Some(t_date) = sqlx::query_scalar::<_, NaiveDate>(
            r#"SELECT trade_date FROM trades WHERE id = $1 AND firm_id = $2 AND status = 'posted'"#,
        )
        .bind(trade_id)
        .bind(self.firm_id)
        .fetch_optional(&mut *tx)
        .await?
        else {
            return Err(DbError::NotFound("Posted trade not found".into()));
        };
        self.assert_date_in_open_fy(&mut tx, t_date).await?;

        let voucher_id: Option<Option<Uuid>> = sqlx::query_scalar(
            r#"UPDATE trades SET status = 'voided'
               WHERE id = $1 AND firm_id = $2 AND status = 'posted'
               RETURNING voucher_id"#,
        )
        .bind(trade_id)
        .bind(self.firm_id)
        .fetch_optional(&mut *tx)
        .await?;

        let Some(maybe_vid) = voucher_id else {
            return Err(DbError::NotFound("Posted trade not found".into()));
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
               VALUES ($1, 'trade', $2, 'void', $3, $4, $5)"#,
        )
        .bind(self.firm_id)
        .bind(trade_id)
        .bind(actor)
        .bind(workstation)
        .bind(serde_json::json!({ "reason": reason.trim() }))
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;
        Ok(())
    }

    pub async fn delete_trade(
        &self,
        trade_id: Uuid,
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<(), DbError> {
        let mut tx = self.pool.begin().await?;

        if let Some((prefix, no)) = sqlx::query_as::<_, (String, i64)>(
            r#"SELECT note_prefix, note_no FROM credit_notes
               WHERE firm_id = $1 AND original_trade_id = $2 LIMIT 1"#,
        )
        .bind(self.firm_id)
        .bind(trade_id)
        .fetch_optional(&mut *tx)
        .await?
        {
            return Err(DbError::Core(counts_core::CoreError::InvalidVoucher(
                format!("Cannot delete: linked to credit/debit note {prefix}-{no:05}."),
            )));
        }

        if let Some((v_prefix, v_no)) = sqlx::query_as::<_, (String, i64)>(
            r#"SELECT v.voucher_prefix, v.voucher_no
               FROM voucher_bill_allocations vba
               INNER JOIN vouchers v ON v.id = vba.voucher_id
               WHERE vba.firm_id = $1 AND vba.trade_id = $2
               LIMIT 1"#,
        )
        .bind(self.firm_id)
        .bind(trade_id)
        .fetch_optional(&mut *tx)
        .await?
        {
            return Err(DbError::Core(counts_core::CoreError::InvalidVoucher(
                format!(
                    "Cannot delete: payment/receipt {v_prefix}-{v_no:05} is allocated to this bill. Delete that voucher first."
                ),
            )));
        }

        let linked_dispatch: Option<i32> = sqlx::query_scalar(
            r#"SELECT 1 FROM dispatches WHERE firm_id = $1 AND linked_trade_id = $2 LIMIT 1"#,
        )
        .bind(self.firm_id)
        .bind(trade_id)
        .fetch_optional(&mut *tx)
        .await?;
        if linked_dispatch.is_some() {
            return Err(DbError::Core(counts_core::CoreError::InvalidVoucher(
                "Cannot delete: linked to a Vehicle Dispatch entry.".into(),
            )));
        }

        let linked_crate: Option<i32> = sqlx::query_scalar(
            r#"SELECT 1 FROM crate_movements WHERE firm_id = $1 AND trade_id = $2 LIMIT 1"#,
        )
        .bind(self.firm_id)
        .bind(trade_id)
        .fetch_optional(&mut *tx)
        .await?;
        if linked_crate.is_some() {
            return Err(DbError::Core(counts_core::CoreError::InvalidVoucher(
                "Cannot delete: linked to a Crate / Box movement.".into(),
            )));
        }

        let Some((bill_prefix, bill_no, t_date, net_amount, maybe_vid, seller_name, buyer_name)) =
            sqlx::query_as::<
                _,
                (
                    String,
                    i64,
                    NaiveDate,
                    Decimal,
                    Option<Uuid>,
                    Option<String>,
                    Option<String>,
                ),
            >(
                r#"SELECT bill_prefix, bill_no, trade_date, net_amount, voucher_id, seller_name, buyer_name
                   FROM trades
                   WHERE id = $1 AND firm_id = $2"#,
            )
            .bind(trade_id)
            .bind(self.firm_id)
            .fetch_optional(&mut *tx)
            .await?
        else {
            return Err(DbError::NotFound("Trade not found".into()));
        };
        self.assert_date_in_open_fy(&mut tx, t_date).await?;

        let deleted = sqlx::query(r#"DELETE FROM trades WHERE id = $1 AND firm_id = $2"#)
            .bind(trade_id)
            .bind(self.firm_id)
            .execute(&mut *tx)
            .await?;
        if deleted.rows_affected() == 0 {
            return Err(DbError::NotFound("Trade not found".into()));
        }

        if let Some(vid) = maybe_vid {
            sqlx::query(r#"DELETE FROM vouchers WHERE id = $1 AND firm_id = $2"#)
                .bind(vid)
                .bind(self.firm_id)
                .execute(&mut *tx)
                .await?;
        }

        sqlx::query(
            r#"INSERT INTO audit_log (firm_id, entity_type, entity_id, action, actor, workstation, details)
               VALUES ($1, 'trade', $2, 'delete', $3, $4, $5)"#,
        )
        .bind(self.firm_id)
        .bind(trade_id)
        .bind(actor)
        .bind(workstation)
        .bind(serde_json::json!({
            "bill_no": format!("{bill_prefix}-{bill_no:05}"),
            "date": t_date.to_string(),
            "net_amount": net_amount.to_string(),
            "seller": seller_name,
            "buyer": buyer_name,
        }))
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;
        Ok(())
    }

}
