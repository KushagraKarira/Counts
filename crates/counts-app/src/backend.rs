use chrono::NaiveDate;
use counts_core::{Firm, NewVoucherRequest, Party, Voucher};
use counts_db::memory::MemoryStore;
use counts_db::postgres::PostgresStore;
use counts_db::{DaybookSnapshot, DbError, NewPartyRequest};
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
