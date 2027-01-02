use chrono::NaiveDate;
use counts_core::{
    Commodity, CrateMovement, CrateType, Firm, NewCrateMovementRequest, NewTradeRequest,
    NewVoucherRequest, Party, PartyBalanceSummary, PartyStatement, Trade, UserAccount, UserRole,
    Voucher,
};
use counts_db::postgres::PostgresStore;
use counts_db::{
    CommodityFormRequest, CrateSnapshot, CrateTypeFormRequest, CreateUserRequest, DaybookSnapshot,
    DbError, MisSnapshot, NewPartyRequest, PartyFormRequest,
};
use tokio::runtime::Runtime;
use uuid::Uuid;

pub struct DataBackend {
    store: PostgresStore,
    rt: Runtime,
}

impl DataBackend {
    pub fn connect_postgres_with_firm(
        database_url: &str,
        preferred_firm_id: Option<Uuid>,
    ) -> Result<Self, DbError> {
        let rt = Runtime::new().map_err(DbError::Io)?;
        let store =
            rt.block_on(PostgresStore::connect_with_firm(database_url, preferred_firm_id))?;
        Ok(Self { store, rt })
    }

    pub fn firm_id(&self) -> Uuid {
        self.store.firm_id()
    }

    pub fn list_firms(&self) -> Result<Vec<Firm>, DbError> {
        self.rt.block_on(self.store.list_firms())
    }

    pub fn create_firm(&self, name: &str, mandi_name: Option<&str>) -> Result<Firm, DbError> {
        self.rt.block_on(self.store.create_firm(name, mandi_name))
    }

    pub fn switch_firm(&mut self, firm_id: Uuid) -> Result<(), DbError> {
        self.rt.block_on(self.store.switch_firm(firm_id))
    }

    pub fn label(&self) -> &'static str {
        "PostgreSQL (Live)"
    }

    pub fn has_any_users(&self) -> Result<bool, DbError> {
        self.rt.block_on(self.store.has_any_users())
    }

    pub fn bootstrap_root(
        &mut self,
        username: &str,
        display_name: &str,
        password: &str,
    ) -> Result<UserAccount, DbError> {
        self.rt
            .block_on(self.store.bootstrap_root(username, display_name, password))
    }

    pub fn authenticate(
        &mut self,
        username: &str,
        password: &str,
        workstation: Option<&str>,
    ) -> Result<UserAccount, DbError> {
        self.rt
            .block_on(self.store.authenticate(username, password, workstation))
    }

    pub fn list_users(&self) -> Result<Vec<UserAccount>, DbError> {
        self.rt.block_on(self.store.list_users())
    }

    pub fn create_user(
        &mut self,
        req: CreateUserRequest,
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<UserAccount, DbError> {
        self.rt
            .block_on(self.store.create_user(req, actor, workstation))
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
        self.rt.block_on(
            self.store
                .update_user(user_id, display_name, role, is_active, actor, workstation),
        )
    }

    pub fn reset_user_password(
        &mut self,
        user_id: Uuid,
        new_password: &str,
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<(), DbError> {
        self.rt.block_on(
            self.store
                .reset_user_password(user_id, new_password, actor, workstation),
        )
    }

    pub fn delete_user(
        &mut self,
        user_id: Uuid,
        actor_id: Uuid,
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<(), DbError> {
        self.rt.block_on(
            self.store
                .delete_user(user_id, actor_id, actor, workstation),
        )
    }

    pub fn load_mis_snapshot(
        &self,
        from_date: NaiveDate,
        to_date: NaiveDate,
    ) -> Result<MisSnapshot, DbError> {
        self.rt
            .block_on(self.store.load_mis_snapshot(from_date, to_date))
    }

    pub fn load_day_summary(
        &self,
        date: NaiveDate,
    ) -> Result<counts_core::DaySummaryReport, DbError> {
        self.rt.block_on(self.store.load_day_summary(date))
    }

    pub fn load_ageing_report(
        &self,
        as_of_date: NaiveDate,
    ) -> Result<counts_core::AgeingReport, DbError> {
        self.rt.block_on(self.store.load_ageing_report(as_of_date))
    }

    pub fn load_financial_reports(
        &self,
        from_date: NaiveDate,
        to_date: NaiveDate,
    ) -> Result<counts_core::FinancialReportsBundle, DbError> {
        self.rt
            .block_on(self.store.load_financial_reports(from_date, to_date))
    }

    pub fn load_vouchers_range(
        &self,
        types: &[counts_core::VoucherType],
        from_date: NaiveDate,
        to_date: NaiveDate,
    ) -> Result<Vec<Voucher>, DbError> {
        self.rt
            .block_on(self.store.load_vouchers_range(types, from_date, to_date))
    }

    pub fn post_manual_journal(
        &mut self,
        req: counts_core::ManualJournalRequest,
    ) -> Result<Voucher, DbError> {
        self.rt.block_on(self.store.post_manual_journal(req))
    }

    pub fn load_trades_range(
        &self,
        from_date: NaiveDate,
        to_date: NaiveDate,
    ) -> Result<Vec<Trade>, DbError> {
        self.rt
            .block_on(self.store.load_trades_range(from_date, to_date))
    }

    pub fn load_daybook(&self, date: NaiveDate) -> Result<DaybookSnapshot, DbError> {
        self.rt.block_on(self.store.load_daybook(date))
    }

    pub fn fetch_party_summaries(
        &self,
        include_archived: bool,
    ) -> Result<Vec<PartyBalanceSummary>, DbError> {
        self.rt
            .block_on(self.store.fetch_party_summaries(include_archived))
    }

    pub fn load_party_statement(
        &self,
        party_id: Uuid,
        from_date: NaiveDate,
        to_date: NaiveDate,
    ) -> Result<PartyStatement, DbError> {
        self.rt
            .block_on(self.store.load_party_statement(party_id, from_date, to_date))
    }

    pub fn post_voucher(&mut self, req: NewVoucherRequest) -> Result<Voucher, DbError> {
        self.rt.block_on(self.store.post_voucher(req))
    }

    pub fn void_voucher(
        &mut self,
        voucher_id: Uuid,
        reason: &str,
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<(), DbError> {
        self.rt
            .block_on(self.store.void_voucher(voucher_id, reason, actor, workstation))
    }

    pub fn delete_voucher(
        &mut self,
        voucher_id: Uuid,
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<(), DbError> {
        self.rt
            .block_on(self.store.delete_voucher(voucher_id, actor, workstation))
    }

    pub fn create_party(&mut self, req: NewPartyRequest) -> Result<Party, DbError> {
        self.rt.block_on(self.store.create_party(req))
    }

    pub fn upsert_party(
        &mut self,
        party_id: Option<Uuid>,
        req: PartyFormRequest,
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<Party, DbError> {
        self.rt
            .block_on(self.store.upsert_party(party_id, req, actor, workstation))
    }

    pub fn set_party_active(
        &mut self,
        party_id: Uuid,
        active: bool,
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<(), DbError> {
        self.rt
            .block_on(self.store.set_party_active(party_id, active, actor, workstation))
    }

    pub fn list_commodities(&self, include_archived: bool) -> Result<Vec<Commodity>, DbError> {
        self.rt
            .block_on(self.store.list_commodities(include_archived))
    }

    pub fn upsert_commodity(
        &mut self,
        commodity_id: Option<Uuid>,
        req: CommodityFormRequest,
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<Commodity, DbError> {
        self.rt
            .block_on(self.store.upsert_commodity(commodity_id, req, actor, workstation))
    }

    pub fn set_commodity_active(
        &mut self,
        commodity_id: Uuid,
        active: bool,
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<(), DbError> {
        self.rt.block_on(
            self.store
                .set_commodity_active(commodity_id, active, actor, workstation),
        )
    }

    pub fn post_trade(&mut self, req: NewTradeRequest) -> Result<Trade, DbError> {
        self.rt.block_on(self.store.post_trade(req))
    }

    pub fn void_trade(
        &mut self,
        trade_id: Uuid,
        reason: &str,
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<(), DbError> {
        self.rt
            .block_on(self.store.void_trade(trade_id, reason, actor, workstation))
    }

    pub fn delete_trade(
        &mut self,
        trade_id: Uuid,
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<(), DbError> {
        self.rt
            .block_on(self.store.delete_trade(trade_id, actor, workstation))
    }

    pub fn load_crate_snapshot(&self, today: NaiveDate) -> Result<CrateSnapshot, DbError> {
        self.rt.block_on(self.store.load_crate_snapshot(today))
    }

    pub fn create_crate_type(&mut self, req: CrateTypeFormRequest) -> Result<CrateType, DbError> {
        self.rt.block_on(self.store.create_crate_type(req))
    }

    pub fn post_crate_movement(
        &mut self,
        req: NewCrateMovementRequest,
    ) -> Result<CrateMovement, DbError> {
        self.rt.block_on(self.store.post_crate_movement(req))
    }

    pub fn void_crate_movement(
        &mut self,
        movement_id: Uuid,
        reason: &str,
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<(), DbError> {
        self.rt.block_on(
            self.store
                .void_crate_movement(movement_id, reason, actor, workstation),
        )
    }

    pub fn update_firm(
        &mut self,
        firm: &Firm,
        _actor: &str,
        _workstation: Option<&str>,
    ) -> Result<(), DbError> {
        self.rt.block_on(self.store.update_firm(firm))
    }

    pub fn load_credit_notes_range(
        &self,
        from_date: NaiveDate,
        to_date: NaiveDate,
    ) -> Result<Vec<counts_core::CreditNote>, DbError> {
        self.rt
            .block_on(self.store.load_credit_notes_range(from_date, to_date))
    }

    pub fn post_credit_note(
        &mut self,
        req: counts_core::NewCreditNoteRequest,
    ) -> Result<counts_core::CreditNote, DbError> {
        self.rt.block_on(self.store.post_credit_note(req))
    }

    pub fn void_credit_note(
        &mut self,
        note_id: Uuid,
        reason: &str,
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<(), DbError> {
        self.rt.block_on(
            self.store
                .void_credit_note(note_id, reason, actor, workstation),
        )
    }

    pub fn load_dispatches_range(
        &self,
        from_date: NaiveDate,
        to_date: NaiveDate,
    ) -> Result<Vec<counts_core::Dispatch>, DbError> {
        self.rt
            .block_on(self.store.load_dispatches_range(from_date, to_date))
    }

    pub fn post_dispatch(
        &mut self,
        req: counts_core::NewDispatchRequest,
    ) -> Result<counts_core::Dispatch, DbError> {
        self.rt.block_on(self.store.post_dispatch(req))
    }

    pub fn update_dispatch_status(
        &mut self,
        dispatch_id: Uuid,
        status: counts_core::DispatchStatus,
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<(), DbError> {
        self.rt.block_on(
            self.store
                .update_dispatch_status(dispatch_id, status, actor, workstation),
        )
    }

    pub fn void_dispatch(
        &mut self,
        dispatch_id: Uuid,
        reason: &str,
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<(), DbError> {
        self.rt.block_on(
            self.store
                .void_dispatch(dispatch_id, reason, actor, workstation),
        )
    }

    pub fn list_financial_years(&self) -> Result<Vec<counts_core::FinancialYear>, DbError> {
        self.rt.block_on(self.store.list_financial_years())
    }

    pub fn close_financial_year(
        &mut self,
        fy_id: Uuid,
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<counts_core::FinancialYear, DbError> {
        self.rt
            .block_on(self.store.close_financial_year(fy_id, actor, workstation))
    }

    pub fn export_firm_backup(&self) -> Result<Vec<u8>, DbError> {
        self.rt.block_on(self.store.export_firm_backup())
    }

    pub fn restore_firm_backup(
        &mut self,
        bytes: &[u8],
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<String, DbError> {
        self.rt
            .block_on(self.store.restore_firm_backup(bytes, actor, workstation))
    }

    pub fn list_narration_presets(&self) -> Result<Vec<String>, DbError> {
        self.rt.block_on(self.store.list_narration_presets())
    }

    pub fn import_bulk_csv(
        &mut self,
        rows: &[counts_core::BulkImportRow],
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<counts_db::postgres::BulkImportSummary, DbError> {
        self.rt
            .block_on(self.store.import_bulk_csv(rows, actor, workstation))
    }

    pub fn list_storage_lots(
        &self,
    ) -> Result<(Vec<counts_core::StorageLot>, Vec<counts_core::StorageMovement>), DbError> {
        self.rt.block_on(self.store.list_storage_lots())
    }

    pub fn create_storage_lot(
        &mut self,
        req: counts_core::NewStorageLotRequest,
        workstation: Option<&str>,
    ) -> Result<counts_core::StorageLot, DbError> {
        self.rt
            .block_on(self.store.create_storage_lot(req, workstation))
    }

    pub fn dispatch_storage_lot(
        &mut self,
        req: counts_core::StorageDispatchRequest,
        workstation: Option<&str>,
    ) -> Result<(), DbError> {
        self.rt
            .block_on(self.store.dispatch_storage_lot(req, workstation))
    }

    pub fn void_storage_lot(
        &mut self,
        lot_id: Uuid,
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<(), DbError> {
        self.rt
            .block_on(self.store.void_storage_lot(lot_id, actor, workstation))
    }

    /// Spawns a background PostgreSQL `LISTEN counts_changes` thread for live multi-PC auto-refresh.
    /// Drops cleanly when the returned receiver is dropped.
    pub fn spawn_live_listener(
        &self,
        ctx: egui::Context,
    ) -> (
        std::sync::mpsc::Receiver<String>,
        std::sync::Arc<std::sync::atomic::AtomicBool>,
    ) {
        self.store.spawn_live_listener(move || {
            ctx.request_repaint();
        })
    }
}
