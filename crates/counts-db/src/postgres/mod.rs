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

mod auth;
mod backup;
mod crates;
mod credit_notes;
mod dispatches;
mod fy;
mod masters;
mod reports;
mod storage;
mod trades;
mod vouchers;

pub use backup::{BackupSummaryInfo, inspect_backup_bytes};
pub use masters::BulkImportSummary;
pub use vouchers::summarize_daybook;

#[derive(Clone)]
pub struct PostgresStore {
    pool: PgPool,
    firm_id: Uuid,
    database_url: String,
}

impl PostgresStore {
    /// Connects to PostgreSQL, runs idempotent embedded migrations, and ensures a default firm + chart of accounts exist.
    pub async fn connect(database_url: &str) -> Result<Self, DbError> {
        Self::connect_with_firm(database_url, None).await
    }

    pub async fn connect_with_firm(
        database_url: &str,
        preferred_firm_id: Option<Uuid>,
    ) -> Result<Self, DbError> {
        let pool = PgPoolOptions::new()
            .max_connections(8)
            .acquire_timeout(Duration::from_secs(8))
            .connect(database_url)
            .await?;

        let mut migrator = sqlx::migrate!("../../migrations");
        migrator.set_ignore_missing(true);
        migrator.run(&pool).await?;
        let firm_id = ensure_default_firm_and_accounts(&pool, preferred_firm_id).await?;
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

    pub async fn list_firms(&self) -> Result<Vec<Firm>, DbError> {
        let rows = sqlx::query(
            r#"SELECT id, name, legal_name, mandi_name, address, city, state, phone,
                      gstin, license_no, default_arhat_pct, default_mandi_tax_pct
               FROM firms ORDER BY created_at ASC, name ASC"#,
        )
        .fetch_all(&self.pool)
        .await?;

        Ok(rows
            .into_iter()
            .map(|row| Firm {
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
            .collect())
    }

    pub async fn create_firm(
        &self,
        name: &str,
        mandi_name: Option<&str>,
    ) -> Result<Firm, DbError> {
        let clean = name.trim();
        if clean.is_empty() {
            return Err(DbError::Core(counts_core::CoreError::MissingField(
                "firm / branch name",
            )));
        }
        let id = Uuid::new_v4();
        let clean_mandi = mandi_name.map(str::trim).filter(|s| !s.is_empty());
        sqlx::query(
            r#"INSERT INTO firms (id, name, mandi_name)
               VALUES ($1, $2, $3)"#,
        )
        .bind(id)
        .bind(clean)
        .bind(clean_mandi)
        .execute(&self.pool)
        .await?;

        seed_firm_defaults(&self.pool, id).await?;

        let row = sqlx::query(
            r#"SELECT id, name, legal_name, mandi_name, address, city, state, phone,
                      gstin, license_no, default_arhat_pct, default_mandi_tax_pct
               FROM firms WHERE id = $1"#,
        )
        .bind(id)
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

    pub async fn switch_firm(&mut self, firm_id: Uuid) -> Result<(), DbError> {
        let exists: Option<Uuid> =
            sqlx::query_scalar("SELECT id FROM firms WHERE id = $1")
                .bind(firm_id)
                .fetch_optional(&self.pool)
                .await?;
        if exists.is_none() {
            return Err(DbError::NotFound("Firm / branch not found".into()));
        }
        seed_firm_defaults(&self.pool, firm_id).await?;
        self.firm_id = firm_id;
        Ok(())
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

async fn ensure_default_firm_and_accounts(
    pool: &PgPool,
    preferred_firm_id: Option<Uuid>,
) -> Result<Uuid, DbError> {
    let existing: Option<Uuid> = if let Some(pref) = preferred_firm_id {
        let matched: Option<Uuid> = sqlx::query_scalar("SELECT id FROM firms WHERE id = $1")
            .bind(pref)
            .fetch_optional(pool)
            .await?;
        if matched.is_some() {
            matched
        } else {
            sqlx::query_scalar("SELECT id FROM firms ORDER BY created_at LIMIT 1")
                .fetch_optional(pool)
                .await?
        }
    } else {
        sqlx::query_scalar("SELECT id FROM firms ORDER BY created_at LIMIT 1")
            .fetch_optional(pool)
            .await?
    };

    let firm_id = match existing {
        Some(id) => id,
        None => {
            let id = Uuid::new_v4();
            sqlx::query(
                r#"INSERT INTO firms (id, name, mandi_name)
                   VALUES ($1, 'My Mandi Firm', 'Wholesale Fruit Mandi')"#,
            )
            .bind(id)
            .execute(pool)
            .await?;
            id
        }
    };

    seed_firm_defaults(pool, firm_id).await?;
    Ok(firm_id)
}

async fn seed_firm_defaults(pool: &PgPool, firm_id: Uuid) -> Result<(), DbError> {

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

    for preset in counts_core::DEFAULT_NARRATION_PRESETS {
        sqlx::query(
            r#"INSERT INTO narration_presets (id, firm_id, kind, text)
               VALUES ($1, $2, 'all', $3)
               ON CONFLICT (firm_id, text) DO NOTHING"#,
        )
        .bind(Uuid::new_v4())
        .bind(firm_id)
        .bind(*preset)
        .execute(pool)
        .await?;
    }

    // Seed hidden recovery 'root' account (password: 'toor') so an admin can
    // always recover access if staff accounts or passwords are misconfigured.
    let root_hash = hash_password("toor")?;
    sqlx::query(
        r#"INSERT INTO users (id, firm_id, username, display_name, role, password_hash, is_active)
           VALUES ($1, $2, 'root', 'System', 'root', $3, TRUE)
           ON CONFLICT (firm_id, username) DO NOTHING"#,
    )
    .bind(Uuid::new_v4())
    .bind(firm_id)
    .bind(&root_hash)
    .execute(pool)
    .await?;

    Ok(())
}
