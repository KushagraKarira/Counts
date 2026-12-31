use chrono::NaiveDate;
use counts_core::{
    CrateMovement, CrateType, Firm, NewCrateMovementRequest, NewTradeRequest, NewVoucherRequest,
    Party, PartyBalanceSummary, PartyStatement, Trade, Voucher,
};
use counts_db::memory::MemoryStore;
use counts_db::postgres::PostgresStore;
use counts_db::{
    CrateSnapshot, CrateTypeFormRequest, DaybookSnapshot, DbError, NewPartyRequest,
    PartyFormRequest,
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
            Self::Preview(mem) => mem.void_voucher(voucher_id, reason),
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
            Self::Preview(mem) => mem.upsert_party(party_id, req),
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
            Self::Preview(mem) => mem.set_party_active(party_id, active),
        }
    }

    pub fn load_trades(&self, date: NaiveDate) -> Result<Vec<Trade>, DbError> {
        match self {
            Self::Postgres { store, rt } => rt.block_on(store.load_trades(date)),
            Self::Preview(mem) => Ok(mem.load_trades(date)),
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
            Self::Preview(mem) => mem.void_trade(trade_id, reason),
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
            Self::Preview(mem) => mem.void_crate_movement(movement_id, reason),
        }
    }

    pub fn update_firm(&mut self, firm: &Firm) -> Result<(), DbError> {
        match self {
            Self::Postgres { store, rt } => rt.block_on(store.update_firm(firm)),
            Self::Preview(mem) => {
                mem.update_firm(firm.clone());
                Ok(())
            }
        }
    }
}
