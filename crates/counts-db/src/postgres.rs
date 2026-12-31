use crate::{CrateSnapshot, CrateTypeFormRequest, DaybookSnapshot, DbError, NewPartyRequest, PartyFormRequest};
use chrono::{NaiveDate, Utc};
use counts_core::{
    Account, AccountSubtype, AccountType, BalanceSide, CashbookSummary, ChargeSide, CrateMovement,
    CrateMovementStatus, CrateMovementType, CrateType, Firm, NewCrateMovementRequest,
    NewTradeRequest, NewVoucherRequest, Party, PartyBalanceSummary, PartyStatement, PartyType,
    PaymentMode, RawPartyEntry, Trade, TradeAccounts, TradeCharge, TradeLine, TradeMode,
    TradeStatus, Voucher, VoucherEntry, VoucherStatus, VoucherType, build_balanced_entries,
    build_party_statement, build_trade_voucher, compute_party_crate_balances, signed_amount,
    summarize_crates,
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
        Ok(Self { pool, firm_id })
    }

    pub fn firm_id(&self) -> Uuid {
        self.firm_id
    }

    pub async fn load_daybook(&self, date: NaiveDate) -> Result<DaybookSnapshot, DbError> {
        let firm = self.fetch_firm().await?;
        let accounts = self.fetch_accounts().await?;
        let parties = self.fetch_parties().await?;
        let opening_balance = self.compute_opening_cash_bank_balance(date).await?;
        let vouchers = self.fetch_vouchers_for_date(date).await?;
        let summary = summarize_daybook(opening_balance, &vouchers);

        Ok(DaybookSnapshot {
            date,
            firm,
            accounts,
            parties,
            vouchers,
            summary,
        })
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
                      v.payment_mode, v.reference_no, v.narration, v.status,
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

        let raw_entries = rows
            .into_iter()
            .map(|r| {
                let prefix: String = r.get("voucher_prefix");
                let num: i64 = r.get("voucher_no");
                RawPartyEntry {
                    voucher_id: r.get("id"),
                    date: r.get("voucher_date"),
                    voucher_no: format!("{prefix}-{num:05}"),
                    voucher_type: VoucherType::from_db(r.get::<String, _>("voucher_type").as_str()),
                    payment_mode: PaymentMode::from_db(r.get::<String, _>("payment_mode").as_str()),
                    reference_no: r.get("reference_no"),
                    narration: r.get("narration"),
                    debit: r.get("debit"),
                    credit: r.get("credit"),
                    status: VoucherStatus::from_db(r.get::<String, _>("status").as_str()),
                }
            })
            .collect();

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

        let mut tx = self.pool.begin().await?;
        let (id, action, created_at) = match party_id {
            None => {
                let id = Uuid::new_v4();
                let now = Utc::now();
                sqlx::query(
                    r#"INSERT INTO parties (
                           id, firm_id, name, party_type, village_or_city, phone, gstin,
                           opening_balance, opening_side, credit_limit, notes, created_at
                       ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)"#,
                )
                .bind(id)
                .bind(self.firm_id)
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
                       SET name = $3, party_type = $4, village_or_city = $5, phone = $6,
                           gstin = $7, opening_balance = $8, opening_side = $9,
                           credit_limit = $10, notes = $11, updated_at = now()
                       WHERE id = $1 AND firm_id = $2
                       RETURNING created_at"#,
                )
                .bind(existing_id)
                .bind(self.firm_id)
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
        .bind(serde_json::json!({ "name": name, "type": req.party_type.as_str() }))
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;

        Ok(Party {
            id,
            firm_id: self.firm_id,
            code: None,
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
        let prefix = req.voucher_type.prefix();

        let mut tx = self.pool.begin().await?;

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
                   narration, status, created_by, workstation, created_at
               ) VALUES (
                   $1, $2, $3, $4, $5, $6,
                   $7, $8, $9, $10, $11,
                   $12, 'posted', $13, $14, $15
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
        let rows = sqlx::query(
            r#"SELECT id, firm_id, voucher_no, voucher_prefix, voucher_date, voucher_type,
                      payment_mode, party_id, party_name_snap, amount, reference_no,
                      narration, status, void_reason, created_by, workstation, created_at
               FROM vouchers
               WHERE firm_id = $1 AND voucher_date = $2 AND voucher_type != 'journal'
               ORDER BY created_at DESC, voucher_no DESC"#,
        )
        .bind(self.firm_id)
        .bind(date)
        .fetch_all(&self.pool)
        .await?;

        let mut vouchers = Vec::with_capacity(rows.len());
        for r in rows {
            let id: Uuid = r.get("id");
            let entry_rows = sqlx::query(
                r#"SELECT id, voucher_id, line_no, account_id, party_id, debit, credit, memo
                   FROM voucher_entries WHERE voucher_id = $1 ORDER BY line_no"#,
            )
            .bind(id)
            .fetch_all(&self.pool)
            .await?;

            let entries = entry_rows
                .into_iter()
                .map(|er| VoucherEntry {
                    id: er.get("id"),
                    voucher_id: er.get("voucher_id"),
                    line_no: er.get("line_no"),
                    account_id: er.get("account_id"),
                    party_id: er.get("party_id"),
                    debit: er.get("debit"),
                    credit: er.get("credit"),
                    memo: er.get("memo"),
                })
                .collect();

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
        let rows = sqlx::query(
            r#"SELECT t.id, t.firm_id, t.bill_no, t.bill_prefix, t.trade_date, t.trade_mode,
                      t.seller_party_id, sp.name AS seller_name,
                      t.buyer_party_id, bp.name AS buyer_name,
                      t.gross_amount, t.total_charges, t.net_amount,
                      t.voucher_id, t.status, t.notes, t.created_at
               FROM trades t
               LEFT JOIN parties sp ON sp.id = t.seller_party_id
               LEFT JOIN parties bp ON bp.id = t.buyer_party_id
               WHERE t.firm_id = $1 AND t.trade_date = $2
               ORDER BY t.created_at DESC, t.bill_no DESC"#,
        )
        .bind(self.firm_id)
        .bind(date)
        .fetch_all(&self.pool)
        .await?;

        let mut trades = Vec::with_capacity(rows.len());
        for r in rows {
            let id: Uuid = r.get("id");
            let line_rows = sqlx::query(
                r#"SELECT commodity_name, lot_no, bags_or_crates, gross_weight, tare_weight,
                          net_weight, rate, amount
                   FROM trade_lines WHERE trade_id = $1 ORDER BY line_no"#,
            )
            .bind(id)
            .fetch_all(&self.pool)
            .await?;

            let lines = line_rows
                .into_iter()
                .map(|lr| TradeLine {
                    commodity_name: lr.get("commodity_name"),
                    lot_no: lr.get("lot_no"),
                    bags_or_crates: lr.get("bags_or_crates"),
                    gross_weight: lr.get("gross_weight"),
                    tare_weight: lr.get("tare_weight"),
                    net_weight: lr.get("net_weight"),
                    rate: lr.get("rate"),
                    amount: lr.get("amount"),
                })
                .collect();

            let charge_rows = sqlx::query(
                r#"SELECT label, side, amount FROM trade_charges WHERE trade_id = $1"#,
            )
            .bind(id)
            .fetch_all(&self.pool)
            .await?;

            let charges = charge_rows
                .into_iter()
                .map(|cr| TradeCharge {
                    label: cr.get("label"),
                    side: ChargeSide::from_db(cr.get::<String, _>("side").as_str()),
                    amount: cr.get("amount"),
                })
                .collect();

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
        ("1001", "Cash in Hand (Galla)", "asset", "cash"),
        ("1002", "Primary Bank A/c", "asset", "bank"),
        ("1003", "UPI / QR Settlement", "asset", "upi"),
        ("1100", "Buyer Receivables (Kharedar)", "asset", "receivable"),
        ("1200", "Farmer / Staff Advances (Udhaar)", "asset", "advance_udhaar"),
        ("2100", "Farmer / Supplier Payables (Kisan)", "liability", "payable"),
        ("4001", "Commission Income (Arhat)", "income", "commission_income"),
        ("4002", "Direct Trading Sales", "income", "trading_sales"),
        ("5001", "Direct Trading Purchases", "expense", "trading_purchase"),
        ("5002", "Mandi Fee / Cess", "expense", "mandi_fee"),
        ("5003", "Hamali / Loading Charges", "expense", "hamali_expense"),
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
        ("GUNNY", "Gunny Bag (Bardana)", Decimal::from(50)),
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

    Ok(firm_id)
}
