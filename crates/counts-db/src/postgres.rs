use crate::{DaybookSnapshot, DbError, NewPartyRequest};
use chrono::{NaiveDate, Utc};
use counts_core::{
    Account, AccountSubtype, AccountType, BalanceSide, CashbookSummary, Firm, NewVoucherRequest,
    Party, PartyType, PaymentMode, Voucher, VoucherEntry, VoucherStatus, VoucherType,
    build_balanced_entries,
};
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

        Ok(rows
            .into_iter()
            .map(|r| Party {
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
            })
            .collect())
    }

    pub async fn create_party(&self, req: NewPartyRequest) -> Result<Party, DbError> {
        let id = Uuid::new_v4();
        let now = Utc::now();
        sqlx::query(
            r#"INSERT INTO parties (id, firm_id, name, party_type, village_or_city, phone, gstin)
               VALUES ($1, $2, $3, $4, $5, $6, $7)"#,
        )
        .bind(id)
        .bind(self.firm_id)
        .bind(req.name.trim())
        .bind(req.party_type.as_str())
        .bind(req.village_or_city.as_deref())
        .bind(req.phone.as_deref())
        .bind(req.gstin.as_deref())
        .execute(&self.pool)
        .await?;

        Ok(Party {
            id,
            firm_id: self.firm_id,
            code: None,
            name: req.name.trim().to_string(),
            party_type: req.party_type,
            village_or_city: req.village_or_city,
            phone: req.phone,
            gstin: req.gstin,
            opening_balance: Decimal::ZERO,
            opening_side: BalanceSide::Dr,
            credit_limit: None,
            notes: None,
            is_active: true,
            created_at: now,
        })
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
               WHERE firm_id = $1 AND voucher_date = $2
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

    Ok(firm_id)
}
