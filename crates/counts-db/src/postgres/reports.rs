use super::*;

impl PostgresStore {
    pub async fn load_mis_snapshot(
        &self,
        from_date: NaiveDate,
        to_date: NaiveDate,
    ) -> Result<MisSnapshot, DbError> {
        let batch_rows = sqlx::query(
            r#"SELECT t.id AS trade_id, t.bill_prefix, t.bill_no, t.trade_date, t.trade_mode,
                      t.status, sp.name AS seller_name, bp.name AS buyer_name,
                      tl.lot_no, tl.commodity_name, tl.bags_or_crates,
                      tl.gross_weight, tl.tare_weight, tl.net_weight, tl.rate, tl.amount
               FROM trade_lines tl
               INNER JOIN trades t ON t.id = tl.trade_id
               LEFT JOIN parties sp ON sp.id = t.seller_party_id
               LEFT JOIN parties bp ON bp.id = t.buyer_party_id
               WHERE t.firm_id = $1 AND t.trade_date >= $2 AND t.trade_date <= $3
               ORDER BY t.trade_date DESC, t.created_at DESC, tl.line_no ASC"#,
        )
        .bind(self.firm_id)
        .bind(from_date)
        .bind(to_date)
        .fetch_all(&self.pool)
        .await?;

        let batches: Vec<BatchRecord> = batch_rows
            .into_iter()
            .map(|r| {
                let prefix: String = r.get("bill_prefix");
                let num: i64 = r.get("bill_no");
                BatchRecord {
                    trade_id: r.get("trade_id"),
                    bill_no: format!("{prefix}-{num:05}"),
                    trade_date: r.get("trade_date"),
                    trade_mode: TradeMode::from_db(r.get::<String, _>("trade_mode").as_str()),
                    status: TradeStatus::from_db(r.get::<String, _>("status").as_str()),
                    lot_no: r.get("lot_no"),
                    commodity_name: r.get("commodity_name"),
                    seller_name: r.get("seller_name"),
                    buyer_name: r.get("buyer_name"),
                    bags_or_crates: r.get("bags_or_crates"),
                    gross_weight: r.get("gross_weight"),
                    tare_weight: r.get("tare_weight"),
                    net_weight: r.get("net_weight"),
                    rate: r.get("rate"),
                    line_amount: r.get("amount"),
                }
            })
            .collect();

        let trade_agg = sqlx::query(
            r#"SELECT
                   COALESCE(SUM(gross_amount) FILTER (WHERE status = 'posted' AND trade_mode = 'commission_agency'), 0) AS patti_gross,
                   COALESCE(SUM(total_charges) FILTER (WHERE status = 'posted'), 0) AS charges,
                   COALESCE(SUM(net_amount) FILTER (WHERE status = 'posted' AND trade_mode = 'direct_sale'), 0) AS sales,
                   COALESCE(SUM(net_amount) FILTER (WHERE status = 'posted' AND trade_mode = 'direct_purchase'), 0) AS purchases,
                   COUNT(*) FILTER (WHERE status = 'voided') AS voided_bills
               FROM trades
               WHERE firm_id = $1 AND trade_date >= $2 AND trade_date <= $3"#,
        )
        .bind(self.firm_id)
        .bind(from_date)
        .bind(to_date)
        .fetch_one(&self.pool)
        .await?;

        let crate_snap = self.load_crate_snapshot(to_date).await?;
        let crate_movements: Vec<CrateMovement> = crate_snap
            .movements
            .into_iter()
            .filter(|m| m.movement_date >= from_date && m.movement_date <= to_date)
            .collect();

        let party_summaries = self.fetch_party_summaries(false).await?;
        let mut total_receivables_dr = Decimal::ZERO;
        let mut total_payables_cr = Decimal::ZERO;
        for ps in party_summaries {
            match ps.closing_side {
                BalanceSide::Dr => total_receivables_dr += ps.closing_balance,
                BalanceSide::Cr => total_payables_cr += ps.closing_balance,
            }
        }

        let audit_rows = sqlx::query(
            r#"SELECT id, entity_type, entity_id, action, actor, workstation,
                      details::text AS details_json, created_at
               FROM audit_log
               WHERE firm_id = $1
               ORDER BY created_at DESC
               LIMIT 500"#,
        )
        .bind(self.firm_id)
        .fetch_all(&self.pool)
        .await?;

        let audit_logs: Vec<AuditLogEntry> = audit_rows
            .into_iter()
            .map(|r| AuditLogEntry {
                id: r.get("id"),
                entity_type: r.get("entity_type"),
                entity_id: r.get("entity_id"),
                action: r.get("action"),
                actor: r.get("actor"),
                workstation: r.get("workstation"),
                details_json: r.get("details_json"),
                created_at: r.get("created_at"),
            })
            .collect();

        let mut total_pkgs = 0i64;
        let mut total_net_weight = Decimal::ZERO;
        let mut active_batches = 0usize;
        for b in &batches {
            if b.status == TradeStatus::Posted {
                active_batches += 1;
                total_pkgs += b.bags_or_crates as i64;
                total_net_weight += b.net_weight;
            }
        }

        let summary = MisSummary {
            total_batches: active_batches,
            total_pkgs,
            total_net_weight: total_net_weight.round_dp(3),
            commission_gross: trade_agg.get("patti_gross"),
            total_charges_arhat: trade_agg.get("charges"),
            direct_sales: trade_agg.get("sales"),
            direct_purchases: trade_agg.get("purchases"),
            total_receivables_dr,
            total_payables_cr,
            pending_crates: crate_snap.summary.total_pending,
            voided_bills: trade_agg.get::<i64, _>("voided_bills").max(0) as usize,
            audit_event_count: audit_logs.len(),
        };

        let all_trades_to_date = self
            .load_trades_range(
                NaiveDate::from_ymd_opt(2000, 1, 1).unwrap_or(to_date),
                to_date,
            )
            .await?;
        let commodities = self.list_commodities(false).await?;
        let fruit_stock = counts_core::build_fruit_stock(&all_trades_to_date, &commodities);

        Ok(MisSnapshot {
            from_date,
            to_date,
            summary,
            batches,
            fruit_stock,
            crate_movements,
            audit_logs,
        })
    }

    pub async fn load_day_summary(
        &self,
        date: NaiveDate,
    ) -> Result<counts_core::DaySummaryReport, DbError> {
        let daybook = self.load_daybook(date).await?;
        let trades = self.load_trades(date).await?;
        let crates = self.load_crate_snapshot(date).await?;
        Ok(counts_core::build_day_summary(
            date,
            &trades,
            &daybook.summary,
            &crates.movements,
            crates.summary.total_pending,
        ))
    }

    /// Loads overdue receivable/payable ageing across all posted trade bills & bill allocations.
    pub async fn load_ageing_report(&self, as_of_date: NaiveDate) -> Result<AgeingReport, DbError> {
        let from_date = NaiveDate::from_ymd_opt(2000, 1, 1).unwrap_or(as_of_date);
        let trades = self.load_trades_range(from_date, as_of_date).await?;

        let party_rows = sqlx::query(
            r#"SELECT id, firm_id, code, name, party_type, village_or_city, phone, gstin,
                      opening_balance, opening_side, credit_limit, notes, is_active, created_at
               FROM parties
               WHERE firm_id = $1
               ORDER BY lower(name)"#,
        )
        .bind(self.firm_id)
        .fetch_all(&self.pool)
        .await?;
        let parties: Vec<Party> = party_rows.iter().map(party_from_row).collect();

        let alloc_rows = sqlx::query(
            r#"SELECT a.voucher_id, a.trade_id, a.party_id, a.side, a.amount
               FROM voucher_bill_allocations a
               JOIN vouchers v ON v.id = a.voucher_id
               JOIN trades t ON t.id = a.trade_id
               WHERE a.firm_id = $1
                 AND v.status = 'posted'
                 AND t.status = 'posted'
                 AND v.voucher_date <= $2"#,
        )
        .bind(self.firm_id)
        .bind(as_of_date)
        .fetch_all(&self.pool)
        .await?;

        let allocations: Vec<BillAllocationRecord> = alloc_rows
            .into_iter()
            .map(|r| BillAllocationRecord {
                voucher_id: r.get("voucher_id"),
                trade_id: r.get("trade_id"),
                party_id: r.get("party_id"),
                side: BillSide::from_db(r.get::<String, _>("side").as_str()),
                amount: r.get("amount"),
            })
            .collect();

        Ok(build_ageing_report(as_of_date, &trades, &parties, &allocations))
    }

    /// Loads Profit & Loss, Balance Sheet, Trial Balance, and Expense Breakdown for `[from_date, to_date]`.
    pub async fn load_financial_reports(
        &self,
        from_date: NaiveDate,
        to_date: NaiveDate,
    ) -> Result<FinancialReportsBundle, DbError> {
        let accounts = self.fetch_accounts().await?;
        let party_rows = sqlx::query(
            r#"SELECT id, firm_id, code, name, party_type, village_or_city, phone, gstin,
                      opening_balance, opening_side, credit_limit, notes, is_active, created_at
               FROM parties
               WHERE firm_id = $1
               ORDER BY lower(name)"#,
        )
        .bind(self.firm_id)
        .fetch_all(&self.pool)
        .await?;
        let parties: Vec<Party> = party_rows.iter().map(party_from_row).collect();

        let entry_rows = sqlx::query(
            r#"SELECT v.voucher_date, ve.account_id, ve.party_id, v.party_id AS voucher_party_id,
                      ve.debit, ve.credit
               FROM voucher_entries ve
               JOIN vouchers v ON v.id = ve.voucher_id
               WHERE v.firm_id = $1
                 AND v.status = 'posted'
                 AND v.voucher_date <= $2"#,
        )
        .bind(self.firm_id)
        .bind(to_date)
        .fetch_all(&self.pool)
        .await?;

        let entries: Vec<PostedEntryLine> = entry_rows
            .into_iter()
            .map(|r| PostedEntryLine {
                voucher_date: r.get("voucher_date"),
                account_id: r.get("account_id"),
                party_id: r.get("party_id"),
                voucher_party_id: r.get("voucher_party_id"),
                debit: r.get("debit"),
                credit: r.get("credit"),
            })
            .collect();

        Ok(build_financial_reports(
            from_date,
            to_date,
            &accounts,
            &parties,
            &entries,
        ))
    }

}
