use crate::auth::{hash_password, verify_password};
use crate::{
    CommodityFormRequest, CrateSnapshot, CrateTypeFormRequest, CreateUserRequest, DaybookSnapshot,
    DbError, MisSnapshot, NewPartyRequest, PartyFormRequest,
};
use chrono::{NaiveDate, Utc};
use counts_core::{
    Account, AccountSubtype, AccountType, AgeingReport, AuditLogEntry, BalanceSide, BatchRecord,
    BillAllocationRecord, BillSide, CashbookSummary, ChargeSide, Commodity, CommodityUnit,
    CrateMovement, CrateMovementStatus, CrateMovementType, CrateType, CreditNote, CreditNoteStatus,
    CreditNoteType, Dispatch, DispatchStatus, FinancialReportsBundle, Firm, ManualJournalRequest,
    MisSummary, NewCrateMovementRequest, NewCreditNoteRequest, NewDispatchRequest, NewTradeRequest,
    NewVoucherRequest, Party, PartyBalanceSummary, PartyStatement, PartyType, PaymentMode,
    PostedEntryLine, RawPartyEntry, Trade, TradeAccounts, TradeCharge, TradeLedgerDetail,
    TradeLine, TradeMode, TradeStatus, UserAccount, UserRole, Voucher, VoucherEntry,
    VoucherStatus, VoucherType, build_ageing_report, build_balanced_entries,
    build_credit_note_entries, build_dispatch_entries, build_financial_reports,
    build_manual_journal_entries, build_party_statement, build_trade_voucher,
    compute_party_crate_balances, signed_amount, summarize_crates, validate_bill_allocations,
};
use std::collections::HashMap;
use rust_decimal::Decimal;
use sqlx::postgres::PgPoolOptions;
use sqlx::{PgPool, Row};
use std::time::Duration;
use uuid::Uuid;

static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("../../migrations");

#[derive(Clone)]
pub struct PostgresStore {
    pool: PgPool,
    firm_id: Uuid,
    database_url: String,
}

impl PostgresStore {
    /// Connects to PostgreSQL, runs idempotent embedded migrations, and ensures a default firm + chart of accounts exist.
    pub async fn connect(database_url: &str) -> Result<Self, DbError> {
        let pool = PgPoolOptions::new()
            .max_connections(8)
            .acquire_timeout(Duration::from_secs(8))
            .connect(database_url)
            .await?;

        MIGRATOR.run(&pool).await?;
        let firm_id = ensure_default_firm_and_accounts(&pool).await?;
        Ok(Self {
            pool,
            firm_id,
            database_url: database_url.to_string(),
        })
    }

    pub fn firm_id(&self) -> Uuid {
        self.firm_id
    }

    pub fn database_url(&self) -> &str {
        &self.database_url
    }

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

    async fn advisory_lock_seq(
        &self,
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        scope: &str,
    ) -> Result<(), DbError> {
        let key = format!("{}:{scope}", self.firm_id);
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
            .bind(key)
            .execute(&mut **tx)
            .await?;
        Ok(())
    }

    pub async fn list_commodities(&self, include_archived: bool) -> Result<Vec<Commodity>, DbError> {
        let rows = if include_archived {
            sqlx::query(
                r#"SELECT id, firm_id, code, name, unit, default_rate, hsn_code, gst_rate_pct, notes, is_active
                   FROM commodities
                   WHERE firm_id = $1
                   ORDER BY is_active DESC, lower(name)"#,
            )
            .bind(self.firm_id)
            .fetch_all(&self.pool)
            .await?
        } else {
            sqlx::query(
                r#"SELECT id, firm_id, code, name, unit, default_rate, hsn_code, gst_rate_pct, notes, is_active
                   FROM commodities
                   WHERE firm_id = $1 AND is_active = TRUE
                   ORDER BY lower(name)"#,
            )
            .bind(self.firm_id)
            .fetch_all(&self.pool)
            .await?
        };

        Ok(rows
            .into_iter()
            .map(|r| Commodity {
                id: r.get("id"),
                firm_id: r.get("firm_id"),
                code: r.get("code"),
                name: r.get("name"),
                unit: CommodityUnit::from_db(r.get::<String, _>("unit").as_str()),
                default_rate: r.get("default_rate"),
                hsn_code: r.get("hsn_code"),
                gst_rate_pct: r.get("gst_rate_pct"),
                notes: r.get("notes"),
                is_active: r.get("is_active"),
            })
            .collect())
    }

    pub async fn upsert_commodity(
        &self,
        commodity_id: Option<Uuid>,
        req: CommodityFormRequest,
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<Commodity, DbError> {
        let name = req.name.trim();
        if name.is_empty() {
            return Err(DbError::Core(counts_core::CoreError::MissingField(
                "fruit name",
            )));
        }
        let code = req
            .code
            .map(|s| s.trim().to_uppercase())
            .filter(|s| !s.is_empty());
        let default_rate = req.default_rate.max(Decimal::ZERO).round_dp(2);
        let gst_rate = req.gst_rate_pct.max(Decimal::ZERO).round_dp(2);
        let hsn = req
            .hsn_code
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let notes = req
            .notes
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        let (id, action, is_active) = match commodity_id {
            None => {
                let id = Uuid::new_v4();
                sqlx::query(
                    r#"INSERT INTO commodities (
                           id, firm_id, code, name, unit, default_rate, hsn_code, gst_rate_pct, notes, is_active
                       )
                       VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, TRUE)"#,
                )
                .bind(id)
                .bind(self.firm_id)
                .bind(&code)
                .bind(name)
                .bind(req.unit.as_str())
                .bind(default_rate)
                .bind(&hsn)
                .bind(gst_rate)
                .bind(&notes)
                .execute(&self.pool)
                .await?;
                (id, "create", true)
            }
            Some(id) => {
                let active: Option<bool> = sqlx::query_scalar(
                    r#"UPDATE commodities
                       SET code = $3, name = $4, unit = $5, default_rate = $6, hsn_code = $7,
                           gst_rate_pct = $8, notes = $9
                       WHERE firm_id = $1 AND id = $2
                       RETURNING is_active"#,
                )
                .bind(self.firm_id)
                .bind(id)
                .bind(&code)
                .bind(name)
                .bind(req.unit.as_str())
                .bind(default_rate)
                .bind(&hsn)
                .bind(gst_rate)
                .bind(&notes)
                .fetch_optional(&self.pool)
                .await?;
                let is_active =
                    active.ok_or_else(|| DbError::NotFound("Fruit not found".into()))?;
                (id, "update", is_active)
            }
        };

        sqlx::query(
            r#"INSERT INTO audit_log (firm_id, entity_type, entity_id, action, actor, workstation, details)
               VALUES ($1, 'commodity', $2, $3, $4, $5, $6)"#,
        )
        .bind(self.firm_id)
        .bind(id)
        .bind(action)
        .bind(actor)
        .bind(workstation)
        .bind(serde_json::json!({ "name": name, "code": code, "unit": req.unit.as_str() }))
        .execute(&self.pool)
        .await?;

        Ok(Commodity {
            id,
            firm_id: self.firm_id,
            code,
            name: name.to_string(),
            unit: req.unit,
            default_rate,
            hsn_code: hsn,
            gst_rate_pct: gst_rate,
            notes,
            is_active,
        })
    }

    pub async fn set_commodity_active(
        &self,
        commodity_id: Uuid,
        active: bool,
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<(), DbError> {
        let res = sqlx::query(
            "UPDATE commodities SET is_active = $3 WHERE firm_id = $1 AND id = $2",
        )
        .bind(self.firm_id)
        .bind(commodity_id)
        .bind(active)
        .execute(&self.pool)
        .await?;
        if res.rows_affected() == 0 {
            return Err(DbError::NotFound("Fruit not found".into()));
        }
        sqlx::query(
            r#"INSERT INTO audit_log (firm_id, entity_type, entity_id, action, actor, workstation, details)
               VALUES ($1, 'commodity', $2, $3, $4, $5, $6)"#,
        )
        .bind(self.firm_id)
        .bind(commodity_id)
        .bind(if active { "restore" } else { "archive" })
        .bind(actor)
        .bind(workstation)
        .bind(serde_json::json!({ "is_active": active }))
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn fetch_firm(&self) -> Result<Firm, DbError> {
        let row = sqlx::query(
            r#"SELECT id, name, legal_name, mandi_name, address, city, state, phone,
                      gstin, license_no, default_arhat_pct, default_mandi_tax_pct
               FROM firms WHERE id = $1"#,
        )
        .bind(self.firm_id)
        .fetch_one(&self.pool)
        .await?;

        Ok(Firm {
            id: row.get("id"),
            name: row.get("name"),
            legal_name: row.get("legal_name"),
            mandi_name: row.get("mandi_name"),
            address: row.get("address"),
            city: row.get("city"),
            state: row.get("state"),
            phone: row.get("phone"),
            gstin: row.get("gstin"),
            license_no: row.get("license_no"),
            default_arhat_pct: row.get("default_arhat_pct"),
            default_mandi_tax_pct: row.get("default_mandi_tax_pct"),
        })
    }

    pub async fn update_firm(&self, firm: &Firm) -> Result<(), DbError> {
        sqlx::query(
            r#"UPDATE firms
               SET name = $2, legal_name = $3, mandi_name = $4, address = $5,
                   city = $6, state = $7, phone = $8, gstin = $9, license_no = $10,
                   default_arhat_pct = $11, default_mandi_tax_pct = $12, updated_at = now()
               WHERE id = $1"#,
        )
        .bind(self.firm_id)
        .bind(&firm.name)
        .bind(&firm.legal_name)
        .bind(&firm.mandi_name)
        .bind(&firm.address)
        .bind(&firm.city)
        .bind(&firm.state)
        .bind(&firm.phone)
        .bind(&firm.gstin)
        .bind(&firm.license_no)
        .bind(firm.default_arhat_pct)
        .bind(firm.default_mandi_tax_pct)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn fetch_accounts(&self) -> Result<Vec<Account>, DbError> {
        let rows = sqlx::query(
            r#"SELECT id, firm_id, code, name, account_type, subtype, party_id,
                      opening_balance, opening_side, is_system, is_active
               FROM accounts
               WHERE firm_id = $1 AND is_active = TRUE
               ORDER BY code"#,
        )
        .bind(self.firm_id)
        .fetch_all(&self.pool)
        .await?;

        Ok(rows
            .into_iter()
            .map(|r| Account {
                id: r.get("id"),
                firm_id: r.get("firm_id"),
                code: r.get("code"),
                name: r.get("name"),
                account_type: AccountType::from_db(r.get::<String, _>("account_type").as_str()),
                subtype: AccountSubtype::from_db(r.get::<String, _>("subtype").as_str()),
                party_id: r.get("party_id"),
                opening_balance: r.get("opening_balance"),
                opening_side: BalanceSide::from_db(r.get::<String, _>("opening_side").as_str()),
                is_system: r.get("is_system"),
                is_active: r.get("is_active"),
            })
            .collect())
    }

    pub async fn fetch_parties(&self) -> Result<Vec<Party>, DbError> {
        let rows = sqlx::query(
            r#"SELECT id, firm_id, code, name, party_type, village_or_city, phone, gstin,
                      opening_balance, opening_side, credit_limit, notes, is_active, created_at
               FROM parties
               WHERE firm_id = $1 AND is_active = TRUE
               ORDER BY lower(name)"#,
        )
        .bind(self.firm_id)
        .fetch_all(&self.pool)
        .await?;

        Ok(rows.iter().map(party_from_row).collect())
    }

    pub async fn fetch_party_summaries(
        &self,
        include_archived: bool,
    ) -> Result<Vec<PartyBalanceSummary>, DbError> {
        let rows = sqlx::query(
            r#"SELECT p.id, p.firm_id, p.code, p.name, p.party_type, p.village_or_city, p.phone,
                      p.gstin, p.opening_balance, p.opening_side, p.credit_limit, p.notes,
                      p.is_active, p.created_at,
                      COALESCE(SUM(ve.debit) FILTER (WHERE v.status = 'posted'), 0) AS total_debit,
                      COALESCE(SUM(ve.credit) FILTER (WHERE v.status = 'posted'), 0) AS total_credit,
                      COUNT(DISTINCT v.id) FILTER (WHERE v.status = 'posted') AS entry_count
               FROM parties p
               LEFT JOIN voucher_entries ve ON ve.party_id = p.id
               LEFT JOIN vouchers v ON v.id = ve.voucher_id AND v.firm_id = p.firm_id
               WHERE p.firm_id = $1 AND ($2 OR p.is_active = TRUE)
               GROUP BY p.id
               ORDER BY p.is_active DESC, lower(p.name)"#,
        )
        .bind(self.firm_id)
        .bind(include_archived)
        .fetch_all(&self.pool)
        .await?;

        Ok(rows
            .into_iter()
            .map(|r| {
                let party = party_from_row(&r);
                let total_debit: Decimal = r.get("total_debit");
                let total_credit: Decimal = r.get("total_credit");
                let entry_count: i64 = r.get("entry_count");
                PartyBalanceSummary::from_totals(
                    party,
                    total_debit,
                    total_credit,
                    entry_count.max(0) as usize,
                )
            })
            .collect())
    }

    pub async fn fetch_party_by_id(&self, party_id: Uuid) -> Result<Party, DbError> {
        let row = sqlx::query(
            r#"SELECT id, firm_id, code, name, party_type, village_or_city, phone, gstin,
                      opening_balance, opening_side, credit_limit, notes, is_active, created_at
               FROM parties
               WHERE id = $1 AND firm_id = $2"#,
        )
        .bind(party_id)
        .bind(self.firm_id)
        .fetch_optional(&self.pool)
        .await?
        .ok_or_else(|| DbError::NotFound("Party not found".into()))?;
        Ok(party_from_row(&row))
    }

    pub async fn load_party_statement(
        &self,
        party_id: Uuid,
        from_date: NaiveDate,
        to_date: NaiveDate,
    ) -> Result<PartyStatement, DbError> {
        let party = self.fetch_party_by_id(party_id).await?;
        let base_opening = signed_amount(party.opening_balance, party.opening_side);

        let prior_net: Decimal = sqlx::query_scalar(
            r#"SELECT COALESCE(SUM(ve.debit - ve.credit), 0)
               FROM voucher_entries ve
               INNER JOIN vouchers v ON v.id = ve.voucher_id
               WHERE v.firm_id = $1
                 AND v.status = 'posted'
                 AND ve.party_id = $2
                 AND v.voucher_date < $3"#,
        )
        .bind(self.firm_id)
        .bind(party_id)
        .bind(from_date)
        .fetch_one(&self.pool)
        .await?;

        let rows = sqlx::query(
            r#"SELECT v.id, v.voucher_date, v.voucher_prefix, v.voucher_no, v.voucher_type,
                      v.payment_mode, v.reference_no, v.narration, v.notes, v.status,
                      ve.debit, ve.credit
               FROM voucher_entries ve
               INNER JOIN vouchers v ON v.id = ve.voucher_id
               WHERE v.firm_id = $1
                 AND ve.party_id = $2
                 AND v.voucher_date >= $3
                 AND v.voucher_date <= $4
               ORDER BY v.voucher_date ASC, v.created_at ASC, v.voucher_no ASC, ve.line_no ASC"#,
        )
        .bind(self.firm_id)
        .bind(party_id)
        .bind(from_date)
        .bind(to_date)
        .fetch_all(&self.pool)
        .await?;

        let voucher_ids: Vec<Uuid> = rows.iter().map(|r| r.get::<Uuid, _>("id")).collect();
        let mut trade_details_by_voucher: HashMap<Uuid, TradeLedgerDetail> = HashMap::new();
        if !voucher_ids.is_empty() {
            let trade_rows = sqlx::query(
                r#"SELECT id, voucher_id, bill_prefix, bill_no, trade_mode, notes
                   FROM trades
                   WHERE firm_id = $1 AND voucher_id = ANY($2)"#,
            )
            .bind(self.firm_id)
            .bind(&voucher_ids)
            .fetch_all(&self.pool)
            .await?;

            if !trade_rows.is_empty() {
                let trade_ids: Vec<Uuid> =
                    trade_rows.iter().map(|tr| tr.get::<Uuid, _>("id")).collect();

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
                let mut lines_by_trade: HashMap<Uuid, Vec<TradeLine>> = HashMap::new();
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
                let mut charges_by_trade: HashMap<Uuid, Vec<TradeCharge>> = HashMap::new();
                for cr in charge_rows {
                    let tid: Uuid = cr.get("trade_id");
                    charges_by_trade.entry(tid).or_default().push(TradeCharge {
                        label: cr.get("label"),
                        side: ChargeSide::from_db(cr.get::<String, _>("side").as_str()),
                        amount: cr.get("amount"),
                    });
                }

                for tr in trade_rows {
                    let tid: Uuid = tr.get("id");
                    let vid: Option<Uuid> = tr.get("voucher_id");
                    let Some(vid) = vid else { continue };
                    let bill_prefix: String = tr.get("bill_prefix");
                    let bill_no: i64 = tr.get("bill_no");
                    trade_details_by_voucher.insert(
                        vid,
                        TradeLedgerDetail {
                            trade_mode: TradeMode::from_db(
                                tr.get::<String, _>("trade_mode").as_str(),
                            ),
                            bill_no: format!("{bill_prefix}-{bill_no:05}"),
                            lines: lines_by_trade.remove(&tid).unwrap_or_default(),
                            charges: charges_by_trade.remove(&tid).unwrap_or_default(),
                            notes: tr.get("notes"),
                        },
                    );
                }
            }
        }

        let mut raw_entries = Vec::with_capacity(rows.len());
        for r in rows {
            let vid: Uuid = r.get("id");
            let prefix: String = r.get("voucher_prefix");
            let num: i64 = r.get("voucher_no");
            let trade_details = trade_details_by_voucher.get(&vid).cloned();
            raw_entries.push(RawPartyEntry {
                voucher_id: vid,
                date: r.get("voucher_date"),
                voucher_no: format!("{prefix}-{num:05}"),
                voucher_type: VoucherType::from_db(r.get::<String, _>("voucher_type").as_str()),
                payment_mode: PaymentMode::from_db(r.get::<String, _>("payment_mode").as_str()),
                reference_no: r.get("reference_no"),
                narration: r.get("narration"),
                notes: r.get("notes"),
                trade_details,
                debit: r.get("debit"),
                credit: r.get("credit"),
                status: VoucherStatus::from_db(r.get::<String, _>("status").as_str()),
            });
        }

        Ok(build_party_statement(
            party,
            from_date,
            to_date,
            base_opening + prior_net,
            raw_entries,
        ))
    }

    pub async fn create_party(&self, req: NewPartyRequest) -> Result<Party, DbError> {
        self.upsert_party(
            None,
            PartyFormRequest {
                code: req.code,
                name: req.name,
                party_type: req.party_type,
                village_or_city: req.village_or_city,
                phone: req.phone,
                gstin: req.gstin,
                opening_balance: Decimal::ZERO,
                opening_side: BalanceSide::Dr,
                credit_limit: None,
                notes: None,
            },
            "system",
            None,
        )
        .await
    }

    pub async fn upsert_party(
        &self,
        party_id: Option<Uuid>,
        req: PartyFormRequest,
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<Party, DbError> {
        let name = req.name.trim();
        if name.is_empty() {
            return Err(DbError::Core(counts_core::CoreError::MissingField(
                "party name",
            )));
        }
        let code = req
            .code
            .as_deref()
            .map(|c| c.trim().to_uppercase())
            .filter(|c| !c.is_empty());

        let mut tx = self.pool.begin().await?;
        let (id, action, created_at) = match party_id {
            None => {
                let id = Uuid::new_v4();
                let now = Utc::now();
                sqlx::query(
                    r#"INSERT INTO parties (
                           id, firm_id, code, name, party_type, village_or_city, phone, gstin,
                           opening_balance, opening_side, credit_limit, notes, created_at
                       ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)"#,
                )
                .bind(id)
                .bind(self.firm_id)
                .bind(code.as_deref())
                .bind(name)
                .bind(req.party_type.as_str())
                .bind(req.village_or_city.as_deref())
                .bind(req.phone.as_deref())
                .bind(req.gstin.as_deref())
                .bind(req.opening_balance.abs().round_dp(2))
                .bind(req.opening_side.as_str())
                .bind(req.credit_limit.map(|d| d.abs().round_dp(2)))
                .bind(req.notes.as_deref())
                .bind(now)
                .execute(&mut *tx)
                .await?;
                (id, "create", now)
            }
            Some(existing_id) => {
                let row = sqlx::query(
                    r#"UPDATE parties
                       SET code = $3, name = $4, party_type = $5, village_or_city = $6, phone = $7,
                           gstin = $8, opening_balance = $9, opening_side = $10,
                           credit_limit = $11, notes = $12, updated_at = now()
                       WHERE id = $1 AND firm_id = $2
                       RETURNING created_at"#,
                )
                .bind(existing_id)
                .bind(self.firm_id)
                .bind(code.as_deref())
                .bind(name)
                .bind(req.party_type.as_str())
                .bind(req.village_or_city.as_deref())
                .bind(req.phone.as_deref())
                .bind(req.gstin.as_deref())
                .bind(req.opening_balance.abs().round_dp(2))
                .bind(req.opening_side.as_str())
                .bind(req.credit_limit.map(|d| d.abs().round_dp(2)))
                .bind(req.notes.as_deref())
                .fetch_optional(&mut *tx)
                .await?
                .ok_or_else(|| DbError::NotFound("Party not found".into()))?;
                (existing_id, "update", row.get("created_at"))
            }
        };

        sqlx::query(
            r#"INSERT INTO audit_log (firm_id, entity_type, entity_id, action, actor, workstation, details)
               VALUES ($1, 'party', $2, $3, $4, $5, $6)"#,
        )
        .bind(self.firm_id)
        .bind(id)
        .bind(action)
        .bind(actor)
        .bind(workstation)
        .bind(serde_json::json!({ "code": code, "name": name, "type": req.party_type.as_str() }))
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;

        Ok(Party {
            id,
            firm_id: self.firm_id,
            code,
            name: name.to_string(),
            party_type: req.party_type,
            village_or_city: req.village_or_city,
            phone: req.phone,
            gstin: req.gstin,
            opening_balance: req.opening_balance.abs().round_dp(2),
            opening_side: req.opening_side,
            credit_limit: req.credit_limit.map(|d| d.abs().round_dp(2)),
            notes: req.notes,
            is_active: true,
            created_at,
        })
    }

    pub async fn set_party_active(
        &self,
        party_id: Uuid,
        active: bool,
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<(), DbError> {
        let mut tx = self.pool.begin().await?;
        let res = sqlx::query(
            r#"UPDATE parties SET is_active = $3, updated_at = now()
               WHERE id = $1 AND firm_id = $2"#,
        )
        .bind(party_id)
        .bind(self.firm_id)
        .bind(active)
        .execute(&mut *tx)
        .await?;

        if res.rows_affected() == 0 {
            return Err(DbError::NotFound("Party not found".into()));
        }

        let action = if active { "restore" } else { "archive" };
        sqlx::query(
            r#"INSERT INTO audit_log (firm_id, entity_type, entity_id, action, actor, workstation, details)
               VALUES ($1, 'party', $2, $3, $4, $5, '{}'::jsonb)"#,
        )
        .bind(self.firm_id)
        .bind(party_id)
        .bind(action)
        .bind(actor)
        .bind(workstation)
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;
        Ok(())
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

    pub async fn load_crate_snapshot(&self, today: NaiveDate) -> Result<CrateSnapshot, DbError> {
        let crate_types = self.fetch_crate_types().await?;
        let parties = self.fetch_parties().await?;
        let party_types: HashMap<Uuid, PartyType> =
            parties.into_iter().map(|p| (p.id, p.party_type)).collect();

        let rows = sqlx::query(
            r#"SELECT id, firm_id, movement_no, movement_prefix, movement_date,
                      party_id, party_name_snap, crate_type_id, crate_type_name,
                      movement_type, quantity, deposit_rate, trade_id, notes,
                      status, void_reason, created_by, workstation, created_at
               FROM crate_movements
               WHERE firm_id = $1
               ORDER BY movement_date DESC, created_at DESC, movement_no DESC"#,
        )
        .bind(self.firm_id)
        .fetch_all(&self.pool)
        .await?;

        let movements: Vec<CrateMovement> = rows
            .into_iter()
            .map(|r| CrateMovement {
                id: r.get("id"),
                firm_id: r.get("firm_id"),
                movement_no: r.get("movement_no"),
                movement_prefix: r.get("movement_prefix"),
                movement_date: r.get("movement_date"),
                party_id: r.get("party_id"),
                party_name: r.get("party_name_snap"),
                crate_type_id: r.get("crate_type_id"),
                crate_type_name: r.get("crate_type_name"),
                movement_type: CrateMovementType::from_db(
                    r.get::<String, _>("movement_type").as_str(),
                ),
                quantity: r.get("quantity"),
                deposit_rate: r.get("deposit_rate"),
                trade_id: r.get("trade_id"),
                notes: r.get("notes"),
                status: CrateMovementStatus::from_db(r.get::<String, _>("status").as_str()),
                void_reason: r.get("void_reason"),
                created_by: r.get("created_by"),
                workstation: r.get("workstation"),
                created_at: r.get("created_at"),
            })
            .collect();

        let balances = compute_party_crate_balances(&movements, &crate_types, &party_types);
        let summary = summarize_crates(&balances, &movements, today);

        Ok(CrateSnapshot {
            crate_types,
            movements,
            balances,
            summary,
        })
    }

    pub async fn fetch_crate_types(&self) -> Result<Vec<CrateType>, DbError> {
        let rows = sqlx::query(
            r#"SELECT id, firm_id, code, name, deposit_rate, is_active
               FROM crate_types
               WHERE firm_id = $1 AND is_active = TRUE
               ORDER BY lower(name)"#,
        )
        .bind(self.firm_id)
        .fetch_all(&self.pool)
        .await?;

        Ok(rows
            .into_iter()
            .map(|r| CrateType {
                id: r.get("id"),
                firm_id: r.get("firm_id"),
                code: r.get("code"),
                name: r.get("name"),
                deposit_rate: r.get("deposit_rate"),
                is_active: r.get("is_active"),
            })
            .collect())
    }

    pub async fn create_crate_type(&self, req: CrateTypeFormRequest) -> Result<CrateType, DbError> {
        let code = req.code.trim().to_uppercase();
        let name = req.name.trim();
        if code.is_empty() || name.is_empty() {
            return Err(DbError::Core(counts_core::CoreError::MissingField(
                "crate type code and name",
            )));
        }
        let id = Uuid::new_v4();
        let rate = req.deposit_rate.max(Decimal::ZERO).round_dp(2);
        sqlx::query(
            r#"INSERT INTO crate_types (id, firm_id, code, name, deposit_rate)
               VALUES ($1, $2, $3, $4, $5)
               ON CONFLICT (firm_id, code) DO UPDATE
                 SET name = EXCLUDED.name, deposit_rate = EXCLUDED.deposit_rate, is_active = TRUE
               RETURNING id"#,
        )
        .bind(id)
        .bind(self.firm_id)
        .bind(&code)
        .bind(name)
        .bind(rate)
        .fetch_one(&self.pool)
        .await
        .map(|row| CrateType {
            id: row.get("id"),
            firm_id: self.firm_id,
            code,
            name: name.to_string(),
            deposit_rate: rate,
            is_active: true,
        })
        .map_err(DbError::Sqlx)
    }

    pub async fn post_crate_movement(
        &self,
        req: NewCrateMovementRequest,
    ) -> Result<CrateMovement, DbError> {
        if req.quantity <= 0 {
            return Err(DbError::Core(counts_core::CoreError::NonPositiveAmount));
        }

        let mut tx = self.pool.begin().await?;
        self.advisory_lock_seq(&mut tx, "crate:CR").await?;
        let next_no: i64 = sqlx::query_scalar(
            r#"SELECT COALESCE(MAX(movement_no), 0) + 1
               FROM crate_movements
               WHERE firm_id = $1 AND movement_prefix = 'CR'"#,
        )
        .bind(self.firm_id)
        .fetch_one(&mut *tx)
        .await?;

        let id = Uuid::new_v4();
        let now = Utc::now();
        let rate = req.deposit_rate.max(Decimal::ZERO).round_dp(2);
        sqlx::query(
            r#"INSERT INTO crate_movements (
                   id, firm_id, movement_no, movement_prefix, movement_date,
                   party_id, party_name_snap, crate_type_id, crate_type_name,
                   movement_type, quantity, deposit_rate, trade_id, notes,
                   status, created_by, workstation, created_at
               ) VALUES (
                   $1, $2, $3, 'CR', $4,
                   $5, $6, $7, $8,
                   $9, $10, $11, $12, $13,
                   'posted', $14, $15, $16
               )"#,
        )
        .bind(id)
        .bind(self.firm_id)
        .bind(next_no)
        .bind(req.movement_date)
        .bind(req.party_id)
        .bind(&req.party_name)
        .bind(req.crate_type_id)
        .bind(&req.crate_type_name)
        .bind(req.movement_type.as_str())
        .bind(req.quantity)
        .bind(rate)
        .bind(req.trade_id)
        .bind(req.notes.trim())
        .bind(&req.created_by)
        .bind(req.workstation.as_deref())
        .bind(now)
        .execute(&mut *tx)
        .await?;

        sqlx::query(
            r#"INSERT INTO audit_log (firm_id, entity_type, entity_id, action, actor, workstation, details)
               VALUES ($1, 'crate_movement', $2, 'create', $3, $4, $5)"#,
        )
        .bind(self.firm_id)
        .bind(id)
        .bind(&req.created_by)
        .bind(req.workstation.as_deref())
        .bind(serde_json::json!({
            "movement_no": format!("CR-{next_no:05}"),
            "type": req.movement_type.as_str(),
            "qty": req.quantity,
            "crate": req.crate_type_name,
        }))
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;

        Ok(CrateMovement {
            id,
            firm_id: self.firm_id,
            movement_no: next_no,
            movement_prefix: "CR".to_string(),
            movement_date: req.movement_date,
            party_id: req.party_id,
            party_name: req.party_name,
            crate_type_id: req.crate_type_id,
            crate_type_name: req.crate_type_name,
            movement_type: req.movement_type,
            quantity: req.quantity,
            deposit_rate: rate,
            trade_id: req.trade_id,
            notes: req.notes.trim().to_string(),
            status: CrateMovementStatus::Posted,
            void_reason: None,
            created_by: req.created_by,
            workstation: req.workstation,
            created_at: now,
        })
    }

    pub async fn void_crate_movement(
        &self,
        movement_id: Uuid,
        reason: &str,
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<(), DbError> {
        let mut tx = self.pool.begin().await?;
        let res = sqlx::query(
            r#"UPDATE crate_movements SET status = 'voided', void_reason = $3
               WHERE id = $1 AND firm_id = $2 AND status = 'posted'"#,
        )
        .bind(movement_id)
        .bind(self.firm_id)
        .bind(reason.trim())
        .execute(&mut *tx)
        .await?;

        if res.rows_affected() == 0 {
            return Err(DbError::NotFound("Posted crate movement not found".into()));
        }

        sqlx::query(
            r#"INSERT INTO audit_log (firm_id, entity_type, entity_id, action, actor, workstation, details)
               VALUES ($1, 'crate_movement', $2, 'void', $3, $4, $5)"#,
        )
        .bind(self.firm_id)
        .bind(movement_id)
        .bind(actor)
        .bind(workstation)
        .bind(serde_json::json!({ "reason": reason.trim() }))
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;
        Ok(())
    }

    pub async fn has_any_users(&self) -> Result<bool, DbError> {
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users WHERE firm_id = $1")
            .bind(self.firm_id)
            .fetch_one(&self.pool)
            .await?;
        Ok(count > 0)
    }

    pub async fn bootstrap_root(
        &self,
        username: &str,
        display_name: &str,
        password: &str,
    ) -> Result<UserAccount, DbError> {
        if self.has_any_users().await? {
            return Err(DbError::Auth(
                "Users already exist; sign in with an existing account.".into(),
            ));
        }
        let uname = username.trim().to_lowercase();
        if uname.is_empty() {
            return Err(DbError::Core(counts_core::CoreError::MissingField(
                "username",
            )));
        }
        let dname = if display_name.trim().is_empty() {
            "Administrator".to_string()
        } else {
            display_name.trim().to_string()
        };
        let hash = hash_password(password)?;
        let id = Uuid::new_v4();
        let now = Utc::now();

        sqlx::query(
            r#"INSERT INTO users (id, firm_id, username, display_name, role, password_hash, is_active, created_at)
               VALUES ($1, $2, $3, $4, 'root', $5, TRUE, $6)"#,
        )
        .bind(id)
        .bind(self.firm_id)
        .bind(&uname)
        .bind(&dname)
        .bind(&hash)
        .bind(now)
        .execute(&self.pool)
        .await?;

        Ok(UserAccount {
            id,
            firm_id: self.firm_id,
            username: uname,
            display_name: dname,
            role: UserRole::Root,
            is_active: true,
            last_login_at: Some(now),
            created_at: now,
        })
    }

    pub async fn authenticate(
        &self,
        username: &str,
        password: &str,
        workstation: Option<&str>,
    ) -> Result<UserAccount, DbError> {
        let uname = username.trim().to_lowercase();
        let row = sqlx::query(
            r#"SELECT id, firm_id, username, display_name, role, password_hash, is_active,
                      last_login_at, created_at
               FROM users
               WHERE firm_id = $1 AND lower(username) = $2"#,
        )
        .bind(self.firm_id)
        .bind(&uname)
        .fetch_optional(&self.pool)
        .await?
        .ok_or_else(|| DbError::Auth("Invalid username or password.".into()))?;

        let active: bool = row.get("is_active");
        if !active {
            return Err(DbError::Auth("This user account is deactivated.".into()));
        }
        let stored_hash: String = row.get("password_hash");
        if !verify_password(password, &stored_hash) {
            return Err(DbError::Auth("Invalid username or password.".into()));
        }

        let id: Uuid = row.get("id");
        let now = Utc::now();
        sqlx::query("UPDATE users SET last_login_at = $2 WHERE id = $1")
            .bind(id)
            .bind(now)
            .execute(&self.pool)
            .await?;

        let _ = sqlx::query(
            r#"INSERT INTO audit_log (firm_id, entity_type, entity_id, action, actor, workstation, details)
               VALUES ($1, 'user', $2, 'login', $3, $4, '{}'::jsonb)"#,
        )
        .bind(self.firm_id)
        .bind(id)
        .bind(&uname)
        .bind(workstation)
        .execute(&self.pool)
        .await;

        Ok(UserAccount {
            id,
            firm_id: row.get("firm_id"),
            username: row.get("username"),
            display_name: row.get("display_name"),
            role: UserRole::from_db(row.get::<String, _>("role").as_str()),
            is_active: active,
            last_login_at: Some(now),
            created_at: row.get("created_at"),
        })
    }

    pub async fn list_users(&self) -> Result<Vec<UserAccount>, DbError> {
        let rows = sqlx::query(
            r#"SELECT id, firm_id, username, display_name, role, is_active, last_login_at, created_at
               FROM users
               WHERE firm_id = $1
               ORDER BY CASE role
                   WHEN 'root' THEN 0
                   WHEN 'admin' THEN 1
                   WHEN 'accountant' THEN 2
                   ELSE 3
               END, lower(username)"#,
        )
        .bind(self.firm_id)
        .fetch_all(&self.pool)
        .await?;

        Ok(rows
            .into_iter()
            .map(|r| UserAccount {
                id: r.get("id"),
                firm_id: r.get("firm_id"),
                username: r.get("username"),
                display_name: r.get("display_name"),
                role: UserRole::from_db(r.get::<String, _>("role").as_str()),
                is_active: r.get("is_active"),
                last_login_at: r.get("last_login_at"),
                created_at: r.get("created_at"),
            })
            .collect())
    }

    pub async fn create_user(
        &self,
        req: CreateUserRequest,
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<UserAccount, DbError> {
        let uname = req.username.trim().to_lowercase();
        let dname = req.display_name.trim();
        if uname.is_empty() || dname.is_empty() {
            return Err(DbError::Core(counts_core::CoreError::MissingField(
                "username and display name",
            )));
        }
        let hash = hash_password(&req.password)?;
        let id = Uuid::new_v4();
        let now = Utc::now();

        let mut tx = self.pool.begin().await?;
        sqlx::query(
            r#"INSERT INTO users (id, firm_id, username, display_name, role, password_hash, is_active, created_at)
               VALUES ($1, $2, $3, $4, $5, $6, TRUE, $7)"#,
        )
        .bind(id)
        .bind(self.firm_id)
        .bind(&uname)
        .bind(dname)
        .bind(req.role.as_str())
        .bind(&hash)
        .bind(now)
        .execute(&mut *tx)
        .await?;

        sqlx::query(
            r#"INSERT INTO audit_log (firm_id, entity_type, entity_id, action, actor, workstation, details)
               VALUES ($1, 'user', $2, 'create', $3, $4, $5)"#,
        )
        .bind(self.firm_id)
        .bind(id)
        .bind(actor)
        .bind(workstation)
        .bind(serde_json::json!({ "username": uname, "role": req.role.as_str() }))
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;

        Ok(UserAccount {
            id,
            firm_id: self.firm_id,
            username: uname,
            display_name: dname.to_string(),
            role: req.role,
            is_active: true,
            last_login_at: None,
            created_at: now,
        })
    }

    pub async fn update_user(
        &self,
        user_id: Uuid,
        display_name: &str,
        role: UserRole,
        is_active: bool,
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<(), DbError> {
        let mut tx = self.pool.begin().await?;
        let current_role_str: Option<String> =
            sqlx::query_scalar("SELECT role FROM users WHERE id = $1 AND firm_id = $2")
                .bind(user_id)
                .bind(self.firm_id)
                .fetch_optional(&mut *tx)
                .await?;
        let Some(cur_str) = current_role_str else {
            return Err(DbError::NotFound("User not found".into()));
        };
        let cur_role = UserRole::from_db(&cur_str);
        if cur_role == UserRole::Root && (role != UserRole::Root || !is_active) {
            let root_count: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM users WHERE firm_id = $1 AND role = 'root' AND is_active = TRUE",
            )
            .bind(self.firm_id)
            .fetch_one(&mut *tx)
            .await?;
            if root_count <= 1 {
                return Err(DbError::Auth(
                    "Cannot deactivate or demote the last active administrator account.".into(),
                ));
            }
        }

        sqlx::query(
            r#"UPDATE users SET display_name = $3, role = $4, is_active = $5
               WHERE id = $1 AND firm_id = $2"#,
        )
        .bind(user_id)
        .bind(self.firm_id)
        .bind(display_name.trim())
        .bind(role.as_str())
        .bind(is_active)
        .execute(&mut *tx)
        .await?;

        sqlx::query(
            r#"INSERT INTO audit_log (firm_id, entity_type, entity_id, action, actor, workstation, details)
               VALUES ($1, 'user', $2, 'update', $3, $4, $5)"#,
        )
        .bind(self.firm_id)
        .bind(user_id)
        .bind(actor)
        .bind(workstation)
        .bind(serde_json::json!({ "role": role.as_str(), "is_active": is_active }))
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;
        Ok(())
    }

    pub async fn reset_user_password(
        &self,
        user_id: Uuid,
        new_password: &str,
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<(), DbError> {
        let hash = hash_password(new_password)?;
        let mut tx = self.pool.begin().await?;
        let res = sqlx::query(
            "UPDATE users SET password_hash = $3 WHERE id = $1 AND firm_id = $2",
        )
        .bind(user_id)
        .bind(self.firm_id)
        .bind(&hash)
        .execute(&mut *tx)
        .await?;
        if res.rows_affected() == 0 {
            return Err(DbError::NotFound("User not found".into()));
        }
        sqlx::query(
            r#"INSERT INTO audit_log (firm_id, entity_type, entity_id, action, actor, workstation, details)
               VALUES ($1, 'user', $2, 'password_reset', $3, $4, '{}'::jsonb)"#,
        )
        .bind(self.firm_id)
        .bind(user_id)
        .bind(actor)
        .bind(workstation)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }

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

        Ok(MisSnapshot {
            from_date,
            to_date,
            summary,
            batches,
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

    pub async fn load_dispatches_range(
        &self,
        from_date: NaiveDate,
        to_date: NaiveDate,
    ) -> Result<Vec<Dispatch>, DbError> {
        let rows = sqlx::query(
            r#"SELECT id, firm_id, dispatch_no, dispatch_prefix, dispatch_date, vehicle_no,
                      transporter_party_id, transporter_name, driver_name, driver_phone,
                      origin, destination, linked_trade_id, linked_bill_no, pkgs_count,
                      weight_kg, freight_amount, hamali_amount, advance_paid, payment_mode,
                      voucher_id, notes, status, void_reason, created_by, workstation, created_at
               FROM dispatches
               WHERE firm_id = $1 AND dispatch_date BETWEEN $2 AND $3
               ORDER BY dispatch_date DESC, created_at DESC, dispatch_no DESC"#,
        )
        .bind(self.firm_id)
        .bind(from_date)
        .bind(to_date)
        .fetch_all(&self.pool)
        .await?;

        Ok(rows
            .into_iter()
            .map(|r| Dispatch {
                id: r.get("id"),
                firm_id: r.get("firm_id"),
                dispatch_no: r.get("dispatch_no"),
                dispatch_prefix: r.get("dispatch_prefix"),
                dispatch_date: r.get("dispatch_date"),
                vehicle_no: r.get("vehicle_no"),
                transporter_party_id: r.get("transporter_party_id"),
                transporter_name: r.get("transporter_name"),
                driver_name: r.get("driver_name"),
                driver_phone: r.get("driver_phone"),
                origin: r.get("origin"),
                destination: r.get("destination"),
                linked_trade_id: r.get("linked_trade_id"),
                linked_bill_no: r.get("linked_bill_no"),
                pkgs_count: r.get("pkgs_count"),
                weight_kg: r.get("weight_kg"),
                freight_amount: r.get("freight_amount"),
                hamali_amount: r.get("hamali_amount"),
                advance_paid: r.get("advance_paid"),
                payment_mode: PaymentMode::from_db(r.get::<String, _>("payment_mode").as_str()),
                voucher_id: r.get("voucher_id"),
                notes: r.get("notes"),
                status: DispatchStatus::from_db(r.get::<String, _>("status").as_str()),
                void_reason: r.get("void_reason"),
                created_by: r.get("created_by"),
                workstation: r.get("workstation"),
                created_at: r.get("created_at"),
            })
            .collect())
    }

    pub async fn post_dispatch(&self, req: NewDispatchRequest) -> Result<Dispatch, DbError> {
        let vehicle_no = req.vehicle_no.trim().to_uppercase();
        if vehicle_no.is_empty() {
            return Err(DbError::Core(counts_core::CoreError::MissingField(
                "vehicle number",
            )));
        }

        let freight = req.freight_amount.max(Decimal::ZERO).round_dp(2);
        let hamali = req.hamali_amount.max(Decimal::ZERO).round_dp(2);
        let advance = req.advance_paid.max(Decimal::ZERO).round_dp(2);
        let weight = req.weight_kg.max(Decimal::ZERO).round_dp(3);
        let pkgs = req.pkgs_count.max(0);

        let should_post_voucher =
            req.post_to_ledger && (freight > Decimal::ZERO || hamali > Decimal::ZERO || advance > Decimal::ZERO);

        let (voucher_id, entries, total_voucher_amt) = if should_post_voucher {
            let accounts = self.fetch_accounts().await?;
            let find = |st: AccountSubtype| -> Result<Uuid, DbError> {
                accounts
                    .iter()
                    .find(|a| a.subtype == st)
                    .map(|a| a.id)
                    .ok_or_else(|| {
                        DbError::NotFound(format!("Required system account '{st:?}' missing."))
                    })
            };
            let freight_acc = find(AccountSubtype::Freight)?;
            let hamali_acc = find(AccountSubtype::HamaliExpense)?;
            let cash_subtype = match req.payment_mode {
                PaymentMode::Upi => AccountSubtype::Upi,
                PaymentMode::BankTransfer | PaymentMode::Cheque => AccountSubtype::Bank,
                PaymentMode::Cash | PaymentMode::Mixed => AccountSubtype::Cash,
            };
            let cash_acc = find(cash_subtype).or_else(|_| find(AccountSubtype::Cash))?;
            let pay_acc = find(AccountSubtype::Payable)?;

            let vid = Uuid::new_v4();
            let (entries, total) =
                build_dispatch_entries(vid, &req, freight_acc, hamali_acc, cash_acc, pay_acc)?;
            if entries.is_empty() {
                (None, Vec::new(), Decimal::ZERO)
            } else {
                (Some(vid), entries, total)
            }
        } else {
            (None, Vec::new(), Decimal::ZERO)
        };

        let mut tx = self.pool.begin().await?;
        self.advisory_lock_seq(&mut tx, "dispatch:LR").await?;
        if voucher_id.is_some() {
            self.advisory_lock_seq(&mut tx, "voucher:LR").await?;
        }
        let next_no: i64 = sqlx::query_scalar(
            r#"SELECT COALESCE(MAX(dispatch_no), 0) + 1
               FROM dispatches
               WHERE firm_id = $1 AND dispatch_prefix = 'LR'"#,
        )
        .bind(self.firm_id)
        .fetch_one(&mut *tx)
        .await?;

        let now = Utc::now();
        if let Some(vid) = voucher_id {
            let next_vno: i64 = sqlx::query_scalar(
                r#"SELECT COALESCE(MAX(voucher_no), 0) + 1
                   FROM vouchers
                   WHERE firm_id = $1 AND voucher_prefix = 'LR'"#,
            )
            .bind(self.firm_id)
            .fetch_one(&mut *tx)
            .await?;
            let narration = format!(
                "LR-{next_no:05} · Vehicle {vehicle_no} ({} -> {})",
                req.origin.trim(),
                req.destination.trim()
            );
            sqlx::query(
                r#"INSERT INTO vouchers (
                       id, firm_id, voucher_no, voucher_prefix, voucher_date, voucher_type,
                       payment_mode, party_id, party_name_snap, amount, reference_no,
                       narration, notes, status, created_by, workstation, created_at
                   ) VALUES (
                       $1, $2, $3, 'LR', $4, 'journal',
                       $5, $6, $7, $8, $9,
                       $10, $11, 'posted', $12, $13, $14
                   )"#,
            )
            .bind(vid)
            .bind(self.firm_id)
            .bind(next_vno)
            .bind(req.dispatch_date)
            .bind(req.payment_mode.as_str())
            .bind(req.transporter_party_id)
            .bind(req.transporter_name.as_deref())
            .bind(total_voucher_amt)
            .bind(Some(vehicle_no.as_str()))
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
                .bind(vid)
                .bind(entry.line_no)
                .bind(entry.account_id)
                .bind(entry.party_id)
                .bind(entry.debit)
                .bind(entry.credit)
                .bind(entry.memo.as_deref())
                .execute(&mut *tx)
                .await?;
            }
        }

        let id = Uuid::new_v4();
        let driver_name = req.driver_name.trim().to_string();
        let driver_phone = req.driver_phone.trim().to_string();
        let origin = req.origin.trim().to_string();
        let destination = req.destination.trim().to_string();
        let notes = req.notes.trim().to_string();

        sqlx::query(
            r#"INSERT INTO dispatches (
                   id, firm_id, dispatch_no, dispatch_prefix, dispatch_date, vehicle_no,
                   transporter_party_id, transporter_name, driver_name, driver_phone,
                   origin, destination, linked_trade_id, linked_bill_no, pkgs_count,
                   weight_kg, freight_amount, hamali_amount, advance_paid, payment_mode,
                   voucher_id, notes, status, created_by, workstation, created_at
               ) VALUES (
                   $1, $2, $3, 'LR', $4, $5,
                   $6, $7, $8, $9,
                   $10, $11, $12, $13, $14,
                   $15, $16, $17, $18, $19,
                   $20, $21, 'dispatched', $22, $23, $24
               )"#,
        )
        .bind(id)
        .bind(self.firm_id)
        .bind(next_no)
        .bind(req.dispatch_date)
        .bind(&vehicle_no)
        .bind(req.transporter_party_id)
        .bind(req.transporter_name.as_deref())
        .bind(&driver_name)
        .bind(&driver_phone)
        .bind(&origin)
        .bind(&destination)
        .bind(req.linked_trade_id)
        .bind(req.linked_bill_no.as_deref())
        .bind(pkgs)
        .bind(weight)
        .bind(freight)
        .bind(hamali)
        .bind(advance)
        .bind(req.payment_mode.as_str())
        .bind(voucher_id)
        .bind(&notes)
        .bind(&req.created_by)
        .bind(req.workstation.as_deref())
        .bind(now)
        .execute(&mut *tx)
        .await?;

        sqlx::query(
            r#"INSERT INTO audit_log (firm_id, entity_type, entity_id, action, actor, workstation, details)
               VALUES ($1, 'dispatch', $2, 'create', $3, $4, $5)"#,
        )
        .bind(self.firm_id)
        .bind(id)
        .bind(&req.created_by)
        .bind(req.workstation.as_deref())
        .bind(serde_json::json!({
            "dispatch_no": format!("LR-{next_no:05}"),
            "vehicle_no": vehicle_no,
            "freight": freight.to_string(),
        }))
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;

        Ok(Dispatch {
            id,
            firm_id: self.firm_id,
            dispatch_no: next_no,
            dispatch_prefix: "LR".to_string(),
            dispatch_date: req.dispatch_date,
            vehicle_no,
            transporter_party_id: req.transporter_party_id,
            transporter_name: req.transporter_name,
            driver_name,
            driver_phone,
            origin,
            destination,
            linked_trade_id: req.linked_trade_id,
            linked_bill_no: req.linked_bill_no,
            pkgs_count: pkgs,
            weight_kg: weight,
            freight_amount: freight,
            hamali_amount: hamali,
            advance_paid: advance,
            payment_mode: req.payment_mode,
            voucher_id,
            notes,
            status: DispatchStatus::Dispatched,
            void_reason: None,
            created_by: req.created_by,
            workstation: req.workstation,
            created_at: now,
        })
    }

    pub async fn update_dispatch_status(
        &self,
        dispatch_id: Uuid,
        status: DispatchStatus,
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<(), DbError> {
        if status == DispatchStatus::Voided {
            return self
                .void_dispatch(dispatch_id, "Marked voided", actor, workstation)
                .await;
        }
        let mut tx = self.pool.begin().await?;
        let res = sqlx::query(
            r#"UPDATE dispatches SET status = $3
               WHERE id = $1 AND firm_id = $2 AND status <> 'voided'"#,
        )
        .bind(dispatch_id)
        .bind(self.firm_id)
        .bind(status.as_str())
        .execute(&mut *tx)
        .await?;
        if res.rows_affected() == 0 {
            return Err(DbError::NotFound("Active dispatch not found".into()));
        }
        sqlx::query(
            r#"INSERT INTO audit_log (firm_id, entity_type, entity_id, action, actor, workstation, details)
               VALUES ($1, 'dispatch', $2, 'status', $3, $4, $5)"#,
        )
        .bind(self.firm_id)
        .bind(dispatch_id)
        .bind(actor)
        .bind(workstation)
        .bind(serde_json::json!({ "status": status.as_str() }))
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }

    pub async fn void_dispatch(
        &self,
        dispatch_id: Uuid,
        reason: &str,
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<(), DbError> {
        let mut tx = self.pool.begin().await?;
        let row: Option<Option<Uuid>> = sqlx::query_scalar(
            r#"UPDATE dispatches
               SET status = 'voided', void_reason = $3
               WHERE id = $1 AND firm_id = $2 AND status <> 'voided'
               RETURNING voucher_id"#,
        )
        .bind(dispatch_id)
        .bind(self.firm_id)
        .bind(reason.trim())
        .fetch_optional(&mut *tx)
        .await?;

        let Some(maybe_vid) = row else {
            return Err(DbError::NotFound("Active dispatch not found".into()));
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
               VALUES ($1, 'dispatch', $2, 'void', $3, $4, $5)"#,
        )
        .bind(self.firm_id)
        .bind(dispatch_id)
        .bind(actor)
        .bind(workstation)
        .bind(serde_json::json!({ "reason": reason.trim() }))
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;
        Ok(())
    }

    /// Spawns a background PostgreSQL `LISTEN counts_changes` thread for live multi-PC auto-refresh.
    /// The thread exits cleanly when the returned receiver is dropped.
    pub fn spawn_live_listener<F>(
        &self,
        on_wake: F,
    ) -> (
        std::sync::mpsc::Receiver<String>,
        std::sync::Arc<std::sync::atomic::AtomicBool>,
    )
    where
        F: Fn() + Send + Sync + 'static,
    {
        let db_url = self.database_url.clone();
        let (tx, rx) = std::sync::mpsc::channel::<String>();
        let connected = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let connected_flag = connected.clone();

        std::thread::Builder::new()
            .name("counts-pg-listener".into())
            .spawn(move || {
                let Ok(rt) = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                else {
                    return;
                };
                rt.block_on(async move {
                    let mut backoff_secs = 3u64;
                    loop {
                        match sqlx::postgres::PgListener::connect(&db_url).await {
                            Ok(mut listener) => {
                                if listener.listen("counts_changes").await.is_ok() {
                                    connected_flag
                                        .store(true, std::sync::atomic::Ordering::Relaxed);
                                    on_wake();
                                    backoff_secs = 3;
                                    loop {
                                        match tokio::time::timeout(
                                            std::time::Duration::from_secs(20),
                                            listener.recv(),
                                        )
                                        .await
                                        {
                                            Ok(Ok(notif)) => {
                                                let payload = notif.payload().to_string();
                                                if tx.send(payload).is_err() {
                                                    connected_flag.store(
                                                        false,
                                                        std::sync::atomic::Ordering::Relaxed,
                                                    );
                                                    return;
                                                }
                                                on_wake();
                                            }
                                            Ok(Err(_)) => break,
                                            Err(_) => {
                                                // Periodic check if receiver dropped
                                                if tx.send(String::new()).is_err() {
                                                    connected_flag.store(
                                                        false,
                                                        std::sync::atomic::Ordering::Relaxed,
                                                    );
                                                    return;
                                                }
                                            }
                                        }
                                    }
                                    connected_flag
                                        .store(false, std::sync::atomic::Ordering::Relaxed);
                                    on_wake();
                                }
                            }
                            Err(_) => {
                                connected_flag.store(false, std::sync::atomic::Ordering::Relaxed);
                                on_wake();
                            }
                        }

                        tokio::time::sleep(std::time::Duration::from_secs(backoff_secs)).await;
                        if tx.send(String::new()).is_err() {
                            return;
                        }
                        backoff_secs = (backoff_secs + 2).min(10);
                    }
                });
            })
            .ok();

        (rx, connected)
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

fn party_from_row(r: &sqlx::postgres::PgRow) -> Party {
    Party {
        id: r.get("id"),
        firm_id: r.get("firm_id"),
        code: r.get("code"),
        name: r.get("name"),
        party_type: PartyType::from_db(r.get::<String, _>("party_type").as_str()),
        village_or_city: r.get("village_or_city"),
        phone: r.get("phone"),
        gstin: r.get("gstin"),
        opening_balance: r.get("opening_balance"),
        opening_side: BalanceSide::from_db(r.get::<String, _>("opening_side").as_str()),
        credit_limit: r.get("credit_limit"),
        notes: r.get("notes"),
        is_active: r.get("is_active"),
        created_at: r.get("created_at"),
    }
}

async fn ensure_default_firm_and_accounts(pool: &PgPool) -> Result<Uuid, DbError> {
    let existing: Option<Uuid> = sqlx::query_scalar("SELECT id FROM firms ORDER BY created_at LIMIT 1")
        .fetch_optional(pool)
        .await?;

    let firm_id = match existing {
        Some(id) => id,
        None => {
            let id = Uuid::new_v4();
            sqlx::query(
                r#"INSERT INTO firms (id, name, mandi_name)
                   VALUES ($1, 'JJ Fruits', 'Wholesale Fruit Mandi')"#,
            )
            .bind(id)
            .execute(pool)
            .await?;
            id
        }
    };

    let defaults = [
        ("1001", "Cash in Hand", "asset", "cash"),
        ("1002", "Primary Bank A/c", "asset", "bank"),
        ("1003", "UPI / QR Settlement", "asset", "upi"),
        ("1100", "Buyer Receivables", "asset", "receivable"),
        ("1200", "Farmer / Staff Advances", "asset", "advance_udhaar"),
        ("2100", "Farmer / Supplier Payables", "liability", "payable"),
        ("4001", "Commission Income", "income", "commission_income"),
        ("4002", "Direct Trading Sales", "income", "trading_sales"),
        ("5001", "Direct Trading Purchases", "expense", "trading_purchase"),
        ("5002", "Mandi Fee / Cess", "expense", "mandi_fee"),
        ("5003", "Loading Charges", "expense", "hamali_expense"),
        ("5004", "Freight & Transport Expense", "expense", "freight"),
    ];

    for (code, name, acc_type, subtype) in defaults {
        sqlx::query(
            r#"INSERT INTO accounts (firm_id, code, name, account_type, subtype, is_system)
               VALUES ($1, $2, $3, $4, $5, TRUE)
               ON CONFLICT (firm_id, code) DO NOTHING"#,
        )
        .bind(firm_id)
        .bind(code)
        .bind(name)
        .bind(acc_type)
        .bind(subtype)
        .execute(pool)
        .await?;
    }

    let default_crates = [
        ("PL20", "Plastic Crate (20 kg)", Decimal::from(150)),
        ("MGBOX", "Mango Wooden Box", Decimal::from(80)),
        ("GRCRT", "Grape Carton", Decimal::from(40)),
        ("APCRT", "Apple Carton", Decimal::from(60)),
        ("GUNNY", "Gunny Bag", Decimal::from(50)),
    ];

    for (code, name, rate) in default_crates {
        sqlx::query(
            r#"INSERT INTO crate_types (firm_id, code, name, deposit_rate)
               VALUES ($1, $2, $3, $4)
               ON CONFLICT (firm_id, code) DO NOTHING"#,
        )
        .bind(firm_id)
        .bind(code)
        .bind(name)
        .bind(rate)
        .execute(pool)
        .await?;
    }

    let default_fruits = [
        ("AM", "Alphonso Mango", "kg", Decimal::from(140)),
        ("NG", "Nashik Grapes", "kg", Decimal::from(65)),
        ("SA", "Shimla Apple", "kg", Decimal::from(110)),
        ("BN", "Banana", "crate", Decimal::from(320)),
        ("PM", "Pomegranate", "kg", Decimal::from(125)),
        ("KN", "Kinnow", "box", Decimal::from(450)),
    ];

    for (code, name, unit, rate) in default_fruits {
        sqlx::query(
            r#"INSERT INTO commodities (firm_id, code, name, unit, default_rate)
               VALUES ($1, $2, $3, $4, $5)
               ON CONFLICT (firm_id, name) DO NOTHING"#,
        )
        .bind(firm_id)
        .bind(code)
        .bind(name)
        .bind(unit)
        .bind(rate)
        .execute(pool)
        .await?;
    }

    Ok(firm_id)
}
