use chrono::NaiveDate;
use counts_core::{
    CrateMovement, CrateType, Firm, NewCrateMovementRequest, NewTradeRequest, NewVoucherRequest,
    Party, PartyBalanceSummary, PartyStatement, Trade, UserAccount, UserRole, Voucher,
};
use counts_db::memory::MemoryStore;
use counts_db::postgres::PostgresStore;
use counts_db::{
    CrateSnapshot, CrateTypeFormRequest, CreateUserRequest, DaybookSnapshot, DbError, MisSnapshot,
    NewPartyRequest, PartyFormRequest,
};
use tokio::runtime::Runtime;
use uuid::Uuid;

pub enum DataBackend {
    Postgres {
        store: PostgresStore,
        rt: Runtime,
    },
    Preview(MemoryStore),
}

impl DataBackend {
    pub fn connect_postgres(database_url: &str) -> Result<Self, DbError> {
        let rt = Runtime::new().map_err(DbError::Io)?;
        let store = rt.block_on(PostgresStore::connect(database_url))?;
        Ok(Self::Postgres { store, rt })
    }

    pub fn preview(today: NaiveDate) -> Self {
        Self::Preview(MemoryStore::with_sample_data(today))
    }

    pub fn is_preview(&self) -> bool {
        matches!(self, Self::Preview(_))
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::Postgres { .. } => "PostgreSQL (Live)",
            Self::Preview(_) => "Preview Mode (Not Saved)",
        }
    }

    pub fn has_any_users(&self) -> Result<bool, DbError> {
        match self {
            Self::Postgres { store, rt } => rt.block_on(store.has_any_users()),
            Self::Preview(mem) => Ok(mem.has_any_users()),
        }
    }

    pub fn bootstrap_root(
        &mut self,
        username: &str,
        display_name: &str,
        password: &str,
    ) -> Result<UserAccount, DbError> {
        match self {
            Self::Postgres { store, rt } => {
                rt.block_on(store.bootstrap_root(username, display_name, password))
            }
            Self::Preview(mem) => mem.bootstrap_root(username, display_name, password),
        }
    }

    pub fn authenticate(
        &mut self,
        username: &str,
        password: &str,
        workstation: Option<&str>,
    ) -> Result<UserAccount, DbError> {
        match self {
            Self::Postgres { store, rt } => {
                rt.block_on(store.authenticate(username, password, workstation))
            }
            Self::Preview(mem) => mem.authenticate(username, password, workstation),
        }
    }

    pub fn authenticate_preview_role(
        &mut self,
        role: UserRole,
        workstation: Option<&str>,
    ) -> Result<UserAccount, DbError> {
        match self {
            Self::Preview(mem) => mem.authenticate_preview_role(role, workstation),
            Self::Postgres { .. } => Err(DbError::Auth(
                "Quick role login is only available in Preview Mode.".into(),
            )),
        }
    }

    pub fn list_users(&self) -> Result<Vec<UserAccount>, DbError> {
        match self {
            Self::Postgres { store, rt } => rt.block_on(store.list_users()),
            Self::Preview(mem) => Ok(mem.list_users()),
        }
    }

    pub fn create_user(
        &mut self,
        req: CreateUserRequest,
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<UserAccount, DbError> {
        match self {
            Self::Postgres { store, rt } => {
                rt.block_on(store.create_user(req, actor, workstation))
            }
            Self::Preview(mem) => mem.create_user(req, actor, workstation),
        }
    }

    pub fn update_user(
        &mut self,
        user_id: Uuid,
        display_name: &str,
        role: UserRole,
        is_active: bool,
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<(), DbError> {
        match self {
            Self::Postgres { store, rt } => {
                rt.block_on(store.update_user(user_id, display_name, role, is_active, actor, workstation))
            }
            Self::Preview(mem) => {
                mem.update_user(user_id, display_name, role, is_active, actor, workstation)
            }
        }
    }

    pub fn reset_user_password(
        &mut self,
        user_id: Uuid,
        new_password: &str,
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<(), DbError> {
        match self {
            Self::Postgres { store, rt } => {
                rt.block_on(store.reset_user_password(user_id, new_password, actor, workstation))
            }
            Self::Preview(mem) => {
                mem.reset_user_password(user_id, new_password, actor, workstation)
            }
        }
    }

    pub fn load_mis_snapshot(
        &self,
        from_date: NaiveDate,
        to_date: NaiveDate,
    ) -> Result<MisSnapshot, DbError> {
        match self {
            Self::Postgres { store, rt } => {
                rt.block_on(store.load_mis_snapshot(from_date, to_date))
            }
            Self::Preview(mem) => Ok(mem.load_mis_snapshot(from_date, to_date)),
        }
    }

    pub fn load_day_summary(
        &self,
        date: NaiveDate,
    ) -> Result<counts_core::DaySummaryReport, DbError> {
        match self {
            Self::Postgres { store, rt } => rt.block_on(store.load_day_summary(date)),
            Self::Preview(mem) => Ok(mem.load_day_summary(date)),
        }
    }

    pub fn load_vouchers_range(
        &self,
        types: &[counts_core::VoucherType],
        from_date: NaiveDate,
        to_date: NaiveDate,
    ) -> Result<Vec<Voucher>, DbError> {
        match self {
            Self::Postgres { store, rt } => {
                rt.block_on(store.load_vouchers_range(types, from_date, to_date))
            }
            Self::Preview(mem) => Ok(mem.load_vouchers_range(types, from_date, to_date)),
        }
    }

    pub fn post_manual_journal(
        &mut self,
        req: counts_core::ManualJournalRequest,
    ) -> Result<Voucher, DbError> {
        match self {
            Self::Postgres { store, rt } => rt.block_on(store.post_manual_journal(req)),
            Self::Preview(mem) => mem.post_manual_journal(req),
        }
    }

    pub fn load_trades_range(
        &self,
        from_date: NaiveDate,
        to_date: NaiveDate,
    ) -> Result<Vec<Trade>, DbError> {
        match self {
            Self::Postgres { store, rt } => rt.block_on(store.load_trades_range(from_date, to_date)),
            Self::Preview(mem) => Ok(mem.load_trades_range(from_date, to_date)),
        }
    }

    pub fn load_daybook(&self, date: NaiveDate) -> Result<DaybookSnapshot, DbError> {
        match self {
            Self::Postgres { store, rt } => rt.block_on(store.load_daybook(date)),
            Self::Preview(mem) => Ok(mem.load_daybook(date)),
        }
    }

    pub fn fetch_party_summaries(
        &self,
        include_archived: bool,
    ) -> Result<Vec<PartyBalanceSummary>, DbError> {
        match self {
            Self::Postgres { store, rt } => {
                rt.block_on(store.fetch_party_summaries(include_archived))
            }
            Self::Preview(mem) => Ok(mem.fetch_party_summaries(include_archived)),
        }
    }

    pub fn load_party_statement(
        &self,
        party_id: Uuid,
        from_date: NaiveDate,
        to_date: NaiveDate,
    ) -> Result<PartyStatement, DbError> {
        match self {
            Self::Postgres { store, rt } => {
                rt.block_on(store.load_party_statement(party_id, from_date, to_date))
            }
            Self::Preview(mem) => mem.load_party_statement(party_id, from_date, to_date),
        }
    }

    pub fn post_voucher(&mut self, req: NewVoucherRequest) -> Result<Voucher, DbError> {
        match self {
            Self::Postgres { store, rt } => rt.block_on(store.post_voucher(req)),
            Self::Preview(mem) => mem.post_voucher(req),
        }
    }

    pub fn void_voucher(
        &mut self,
        voucher_id: Uuid,
        reason: &str,
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<(), DbError> {
        match self {
            Self::Postgres { store, rt } => {
                rt.block_on(store.void_voucher(voucher_id, reason, actor, workstation))
            }
            Self::Preview(mem) => mem.void_voucher_as(voucher_id, reason, actor, workstation),
        }
    }

    pub fn create_party(&mut self, req: NewPartyRequest) -> Result<Party, DbError> {
        match self {
            Self::Postgres { store, rt } => rt.block_on(store.create_party(req)),
            Self::Preview(mem) => Ok(mem.create_party(req)),
        }
    }

    pub fn upsert_party(
        &mut self,
        party_id: Option<Uuid>,
        req: PartyFormRequest,
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<Party, DbError> {
        match self {
            Self::Postgres { store, rt } => {
                rt.block_on(store.upsert_party(party_id, req, actor, workstation))
            }
            Self::Preview(mem) => mem.upsert_party_as(party_id, req, actor, workstation),
        }
    }

    pub fn set_party_active(
        &mut self,
        party_id: Uuid,
        active: bool,
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<(), DbError> {
        match self {
            Self::Postgres { store, rt } => {
                rt.block_on(store.set_party_active(party_id, active, actor, workstation))
            }
            Self::Preview(mem) => mem.set_party_active_as(party_id, active, actor, workstation),
        }
    }

    pub fn list_commodities(
        &self,
        include_archived: bool,
    ) -> Result<Vec<counts_core::Commodity>, DbError> {
        match self {
            Self::Postgres { store, rt } => rt.block_on(store.list_commodities(include_archived)),
            Self::Preview(mem) => Ok(mem.list_commodities(include_archived)),
        }
    }

    pub fn upsert_commodity(
        &mut self,
        commodity_id: Option<Uuid>,
        req: counts_db::CommodityFormRequest,
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<counts_core::Commodity, DbError> {
        match self {
            Self::Postgres { store, rt } => {
                rt.block_on(store.upsert_commodity(commodity_id, req, actor, workstation))
            }
            Self::Preview(mem) => mem.upsert_commodity_as(commodity_id, req, actor, workstation),
        }
    }

    pub fn set_commodity_active(
        &mut self,
        commodity_id: Uuid,
        active: bool,
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<(), DbError> {
        match self {
            Self::Postgres { store, rt } => {
                rt.block_on(store.set_commodity_active(commodity_id, active, actor, workstation))
            }
            Self::Preview(mem) => {
                mem.set_commodity_active_as(commodity_id, active, actor, workstation)
            }
        }
    }

    pub fn post_trade(&mut self, req: NewTradeRequest) -> Result<Trade, DbError> {
        match self {
            Self::Postgres { store, rt } => rt.block_on(store.post_trade(req)),
            Self::Preview(mem) => mem.post_trade(req),
        }
    }

    pub fn void_trade(
        &mut self,
        trade_id: Uuid,
        reason: &str,
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<(), DbError> {
        match self {
            Self::Postgres { store, rt } => {
                rt.block_on(store.void_trade(trade_id, reason, actor, workstation))
            }
            Self::Preview(mem) => mem.void_trade_as(trade_id, reason, actor, workstation),
        }
    }

    pub fn load_crate_snapshot(&self, today: NaiveDate) -> Result<CrateSnapshot, DbError> {
        match self {
            Self::Postgres { store, rt } => rt.block_on(store.load_crate_snapshot(today)),
            Self::Preview(mem) => Ok(mem.load_crate_snapshot(today)),
        }
    }

    pub fn create_crate_type(&mut self, req: CrateTypeFormRequest) -> Result<CrateType, DbError> {
        match self {
            Self::Postgres { store, rt } => rt.block_on(store.create_crate_type(req)),
            Self::Preview(mem) => mem.create_crate_type(req),
        }
    }

    pub fn post_crate_movement(
        &mut self,
        req: NewCrateMovementRequest,
    ) -> Result<CrateMovement, DbError> {
        match self {
            Self::Postgres { store, rt } => rt.block_on(store.post_crate_movement(req)),
            Self::Preview(mem) => mem.post_crate_movement(req),
        }
    }

    pub fn void_crate_movement(
        &mut self,
        movement_id: Uuid,
        reason: &str,
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<(), DbError> {
        match self {
            Self::Postgres { store, rt } => {
                rt.block_on(store.void_crate_movement(movement_id, reason, actor, workstation))
            }
            Self::Preview(mem) => {
                mem.void_crate_movement_as(movement_id, reason, actor, workstation)
            }
        }
    }

    pub fn update_firm(
        &mut self,
        firm: &Firm,
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<(), DbError> {
        match self {
            Self::Postgres { store, rt } => rt.block_on(store.update_firm(firm)),
            Self::Preview(mem) => {
                mem.update_firm_as(firm.clone(), actor, workstation);
                Ok(())
            }
        }
    }
}
