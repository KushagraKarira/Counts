use crate::auth::{hash_password, verify_password};
use crate::postgres::summarize_daybook;
use crate::{
    CommodityFormRequest, CrateSnapshot, CrateTypeFormRequest, CreateUserRequest, DaybookSnapshot,
    DbError, MisSnapshot, NewPartyRequest, PartyFormRequest,
};
use chrono::{NaiveDate, Utc};
use counts_core::{
    Account, AccountSubtype, AccountType, AgeingReport, AuditLogEntry, BalanceSide, BatchRecord,
    BillAllocationRecord, BillSide, ChargeSide, Commodity, CommodityUnit, CrateMovement,
    CrateMovementStatus, CrateMovementType, CrateType, CreditNote, CreditNoteStatus, Dispatch,
    DispatchStatus, FinancialReportsBundle, Firm, ManualJournalRequest, MisSummary,
    NewCrateMovementRequest, NewCreditNoteRequest, NewDispatchRequest, NewTradeRequest,
    NewVoucherRequest, Party, PartyBalanceSummary, PartyStatement, PartyType, PaymentMode,
    PostedEntryLine, RawPartyEntry, Trade, TradeAccounts, TradeCharge, TradeLedgerDetail,
    TradeLine, TradeMode, TradeStatus, UserAccount, UserRole, Voucher, VoucherStatus, VoucherType,
    build_ageing_report, build_balanced_entries, build_credit_note_entries,
    build_dispatch_entries, build_financial_reports, build_manual_journal_entries,
    build_party_statement, build_trade_voucher, compute_party_crate_balances, signed_amount,
    summarize_crates, validate_bill_allocations,
};
use rust_decimal::Decimal;
use std::collections::HashMap;
use uuid::Uuid;

/// In-memory store strictly for deterministic unit tests. Changes here are NOT persisted.
pub struct MemoryStore {
    firm: Firm,
    accounts: Vec<Account>,
    parties: Vec<Party>,
    commodities: Vec<Commodity>,
    vouchers: Vec<Voucher>,
    bill_allocations: Vec<BillAllocationRecord>,
    credit_notes: Vec<CreditNote>,
    dispatches: Vec<Dispatch>,
    trades: Vec<Trade>,
    crate_types: Vec<CrateType>,
    crate_movements: Vec<CrateMovement>,
    users: Vec<(UserAccount, String)>,
    audit_logs: Vec<AuditLogEntry>,
    next_audit_id: i64,
    seq: HashMap<String, i64>,
    bill_seq: HashMap<String, i64>,
    cn_seq: HashMap<String, i64>,
    dispatch_seq: i64,
    crate_seq: i64,
}

impl MemoryStore {
    pub fn with_sample_data(today: NaiveDate) -> Self {
        let firm_id = Uuid::new_v4();
        let firm = Firm {
            id: firm_id,
            name: "Sample Mandi Firm".to_string(),
            legal_name: Some("Sample Mandi Wholesale".to_string()),
            mandi_name: Some("Wholesale Fruit Mandi".to_string()),
            address: None,
            city: None,
            state: None,
            phone: None,
            gstin: None,
            license_no: None,
            default_arhat_pct: Decimal::from(6),
            default_mandi_tax_pct: Decimal::from(1),
        };

        let mk_acc = |code: &str, name: &str, at: AccountType, st: AccountSubtype, bal: i64| {
            Account {
                id: Uuid::new_v4(),
                firm_id,
                code: code.into(),
                name: name.into(),
                account_type: at,
                subtype: st,
                party_id: None,
                opening_balance: Decimal::from(bal),
                opening_side: BalanceSide::Dr,
                is_system: true,
                is_active: true,
            }
        };

        let cash = mk_acc("1001", "Cash in Hand", AccountType::Asset, AccountSubtype::Cash, 85000);
        let bank = mk_acc("1002", "Primary Bank A/c", AccountType::Asset, AccountSubtype::Bank, 145000);
        let upi = mk_acc("1003", "UPI / QR Settlement", AccountType::Asset, AccountSubtype::Upi, 0);
        let recv = mk_acc("1100", "Buyer Receivables", AccountType::Asset, AccountSubtype::Receivable, 0);
        let adv = mk_acc("1200", "Farmer / Staff Advances", AccountType::Asset, AccountSubtype::AdvanceUdhaar, 0);
        let pay = mk_acc("2100", "Farmer / Supplier Payables", AccountType::Liability, AccountSubtype::Payable, 0);
        let arhat = mk_acc("4001", "Commission Income", AccountType::Income, AccountSubtype::CommissionIncome, 0);
        let sales = mk_acc("4002", "Direct Trading Sales", AccountType::Income, AccountSubtype::TradingSales, 0);
        let pur = mk_acc("5001", "Direct Trading Purchases", AccountType::Expense, AccountSubtype::TradingPurchase, 0);
        let hamali = mk_acc("5003", "Loading Charges", AccountType::Expense, AccountSubtype::HamaliExpense, 0);
        let freight = mk_acc("5004", "Freight & Transport Expense", AccountType::Expense, AccountSubtype::Freight, 0);

        let now = Utc::now();
        let mk_party = |name: &str,
                        pt: PartyType,
                        loc: &str,
                        phone: &str,
                        opening: i64,
                        side: BalanceSide,
                        limit: Option<i64>| Party {
            id: Uuid::new_v4(),
            firm_id,
            code: None,
            name: name.into(),
            party_type: pt,
            village_or_city: Some(loc.into()),
            phone: Some(phone.into()),
            gstin: None,
            opening_balance: Decimal::from(opening),
            opening_side: side,
            credit_limit: limit.map(Decimal::from),
            notes: None,
            is_active: true,
            created_at: now,
        };

        let p_farmer = mk_party(
            "Ramesh Patil",
            PartyType::Farmer,
            "Pimpalgaon",
            "98220 11101",
            48000,
            BalanceSide::Cr,
            None,
        );
        let p_buyer = mk_party(
            "Fresh Mart",
            PartyType::Buyer,
            "Pune",
            "98220 22202",
            95000,
            BalanceSide::Dr,
            Some(50000),
        );
        let p_trader = mk_party(
            "Mahesh Agro Traders",
            PartyType::Trader,
            "Lasalgaon",
            "98220 33303",
            32000,
            BalanceSide::Dr,
            Some(40000),
        );
        let p_hamal = mk_party(
            "Suresh Loader Team",
            PartyType::Staff,
            "Yard Gate 2",
            "98220 44404",
            0,
            BalanceSide::Cr,
            None,
        );

        let mk_ct = |code: &str, name: &str, rate: i64| CrateType {
            id: Uuid::new_v4(),
            firm_id,
            code: code.into(),
            name: name.into(),
            deposit_rate: Decimal::from(rate),
            is_active: true,
        };
        let ct_pl20 = mk_ct("PL20", "Plastic Crate (20 kg)", 150);
        let ct_mango = mk_ct("MGBOX", "Mango Wooden Box", 80);
        let ct_grape = mk_ct("GRCRT", "Grape Carton", 40);
        let ct_apple = mk_ct("APCRT", "Apple Carton", 60);
        let ct_gunny = mk_ct("GUNNY", "Gunny Bag", 50);

        let mk_user = |username: &str, display_name: &str, role: UserRole| {
            (
                UserAccount {
                    id: Uuid::new_v4(),
                    firm_id,
                    username: username.to_string(),
                    display_name: display_name.to_string(),
                    role,
                    is_active: true,
                    last_login_at: None,
                    created_at: now,
                },
                String::new(), // Blank password for test-only seeded accounts
            )
        };

        let mk_fruit = |code: &str, name: &str, unit: CommodityUnit, rate: i64| Commodity {
            id: Uuid::new_v4(),
            firm_id,
            code: Some(code.into()),
            name: name.into(),
            unit,
            default_rate: Decimal::from(rate),
            hsn_code: None,
            gst_rate_pct: Decimal::ZERO,
            notes: None,
            is_active: true,
        };
        let default_fruits = vec![
            mk_fruit("AM", "Alphonso Mango", CommodityUnit::Kg, 140),
            mk_fruit("NG", "Nashik Grapes", CommodityUnit::Kg, 65),
            mk_fruit("SA", "Shimla Apple", CommodityUnit::Kg, 110),
            mk_fruit("BN", "Banana", CommodityUnit::Crate, 320),
            mk_fruit("PM", "Pomegranate", CommodityUnit::Kg, 125),
            mk_fruit("KN", "Kinnow", CommodityUnit::Box, 450),
        ];

        let mut store = Self {
            firm,
            accounts: vec![cash.clone(), bank.clone(), upi.clone(), recv.clone(), adv.clone(), pay.clone(), arhat, sales, pur, hamali, freight],
            parties: vec![p_farmer.clone(), p_buyer.clone(), p_trader.clone(), p_hamal.clone()],
            commodities: default_fruits,
            vouchers: Vec::new(),
            bill_allocations: Vec::new(),
            credit_notes: Vec::new(),
            dispatches: Vec::new(),
            trades: Vec::new(),
            crate_types: vec![ct_pl20.clone(), ct_mango.clone(), ct_grape, ct_apple.clone(), ct_gunny],
            crate_movements: Vec::new(),
            users: vec![
                (
                    UserAccount {
                        id: Uuid::new_v4(),
                        firm_id,
                        username: "root".to_string(),
                        display_name: "System".to_string(),
                        role: UserRole::Root,
                        is_active: true,
                        last_login_at: None,
                        created_at: now,
                    },
                    hash_password("toor").unwrap_or_default(),
                ),
                mk_user("admin", "Mandi Admin (Preview)", UserRole::Admin),
                mk_user("accountant", "Accountant (Preview)", UserRole::Accountant),
                mk_user("emp", "Counter Staff (Preview)", UserRole::Emp),
            ],
            audit_logs: Vec::new(),
            next_audit_id: 1,
            seq: HashMap::new(),
            bill_seq: HashMap::new(),
            cn_seq: HashMap::new(),
            dispatch_seq: 0,
            crate_seq: 0,
        };

        let sample_crates = [
            NewCrateMovementRequest {
                movement_date: today,
                party_id: p_buyer.id,
                party_name: p_buyer.name.clone(),
                crate_type_id: ct_pl20.id,
                crate_type_name: ct_pl20.name.clone(),
                movement_type: CrateMovementType::Issued,
                quantity: 35,
                deposit_rate: ct_pl20.deposit_rate,
                trade_id: None,
                notes: "Morning dispatch crates".into(),
                created_by: "Owner".into(),
                workstation: Some("preview".into()),
            },
            NewCrateMovementRequest {
                movement_date: today,
                party_id: p_buyer.id,
                party_name: p_buyer.name.clone(),
                crate_type_id: ct_pl20.id,
                crate_type_name: ct_pl20.name.clone(),
                movement_type: CrateMovementType::Returned,
                quantity: 15,
                deposit_rate: ct_pl20.deposit_rate,
                trade_id: None,
                notes: "Empties returned by tempo".into(),
                created_by: "Owner".into(),
                workstation: Some("preview".into()),
            },
            NewCrateMovementRequest {
                movement_date: today,
                party_id: p_trader.id,
                party_name: p_trader.name.clone(),
                crate_type_id: ct_apple.id,
                crate_type_name: ct_apple.name.clone(),
                movement_type: CrateMovementType::Issued,
                quantity: 12,
                deposit_rate: ct_apple.deposit_rate,
                trade_id: None,
                notes: "Shimla apple box dispatch".into(),
                created_by: "Owner".into(),
                workstation: Some("preview".into()),
            },
        ];
        for cm in sample_crates {
            let _ = store.post_crate_movement(cm);
        }

        let samples = [
            NewVoucherRequest {
                voucher_date: today,
                voucher_type: VoucherType::Receipt,
                payment_mode: PaymentMode::Cash,
                party_id: Some(p_buyer.id),
                party_name: Some(p_buyer.name.clone()),
                cash_or_bank_account_id: cash.id,
                counter_account_id: recv.id,
                amount: Decimal::from(42500),
                reference_no: Some("PT-00112".into()),
                narration: "Onion auction settlement (50 bags)".into(),
                notes: "Paid in cash at counter".into(),
                allocations: Vec::new(),
                created_by: "Owner".into(),
                workstation: Some("preview".into()),
            },
            NewVoucherRequest {
                voucher_date: today,
                voucher_type: VoucherType::Receipt,
                payment_mode: PaymentMode::Upi,
                party_id: Some(p_trader.id),
                party_name: Some(p_trader.name.clone()),
                cash_or_bank_account_id: upi.id,
                counter_account_id: recv.id,
                amount: Decimal::from(18750),
                reference_no: Some("UTR43651209876".into()),
                narration: "Direct tomato crate sale".into(),
                notes: String::new(),
                allocations: Vec::new(),
                created_by: "Owner".into(),
                workstation: Some("preview".into()),
            },
            NewVoucherRequest {
                voucher_date: today,
                voucher_type: VoucherType::Payment,
                payment_mode: PaymentMode::BankTransfer,
                party_id: Some(p_farmer.id),
                party_name: Some(p_farmer.name.clone()),
                cash_or_bank_account_id: bank.id,
                counter_account_id: pay.id,
                amount: Decimal::from(31200),
                reference_no: Some("NEFT20261231".into()),
                narration: "Farmer commission payout after charges".into(),
                notes: "Settled via NEFT".into(),
                allocations: Vec::new(),
                created_by: "Owner".into(),
                workstation: Some("preview".into()),
            },
            NewVoucherRequest {
                voucher_date: today,
                voucher_type: VoucherType::AdvanceUdhaar,
                payment_mode: PaymentMode::Cash,
                party_id: Some(p_farmer.id),
                party_name: Some(p_farmer.name.clone()),
                cash_or_bank_account_id: cash.id,
                counter_account_id: adv.id,
                amount: Decimal::from(5000),
                reference_no: None,
                narration: "Diesel & transport advance".into(),
                notes: String::new(),
                allocations: Vec::new(),
                created_by: "Owner".into(),
                workstation: Some("preview".into()),
            },
        ];

        for req in samples {
            let _ = store.post_voucher(req);
        }

        let sample_trades = [
            NewTradeRequest {
                trade_date: today,
                trade_mode: TradeMode::CommissionAgency,
                seller_party_id: Some(p_farmer.id),
                seller_name: Some(p_farmer.name.clone()),
                buyer_party_id: Some(p_buyer.id),
                buyer_name: Some(p_buyer.name.clone()),
                lines: vec![
                    TradeLine::compute(
                        "Alphonso Mango".into(),
                        Some("L-01".into()),
                        20,
                        Decimal::from(210),
                        Decimal::from(10),
                        Decimal::ZERO,
                        Decimal::from(140),
                    ),
                    TradeLine::compute(
                        "Nashik Grapes".into(),
                        Some("L-02".into()),
                        15,
                        Decimal::from(155),
                        Decimal::from(5),
                        Decimal::ZERO,
                        Decimal::from(65),
                    ),
                ],
                charges: vec![
                    TradeCharge {
                        label: "Commission (6%)".into(),
                        side: ChargeSide::DeductFromSeller,
                        amount: Decimal::from(2265),
                    },
                    TradeCharge {
                        label: "Loading Charges".into(),
                        side: ChargeSide::DeductFromSeller,
                        amount: Decimal::from(350),
                    },
                    TradeCharge {
                        label: "Mandi Tax (1%)".into(),
                        side: ChargeSide::AddToBuyer,
                        amount: Decimal::from(378),
                    },
                ],
                notes: Some("Morning auction yard".into()),
                created_by: "Owner".into(),
                workstation: Some("preview".into()),
            },
            NewTradeRequest {
                trade_date: today,
                trade_mode: TradeMode::DirectSale,
                seller_party_id: None,
                seller_name: None,
                buyer_party_id: Some(p_trader.id),
                buyer_name: Some(p_trader.name.clone()),
                lines: vec![TradeLine::compute(
                    "Shimla Apple".into(),
                    None,
                    12,
                    Decimal::ZERO,
                    Decimal::ZERO,
                    Decimal::ZERO,
                    Decimal::from(1350),
                )],
                charges: vec![TradeCharge {
                    label: "Crate Loading".into(),
                    side: ChargeSide::AddToBuyer,
                    amount: Decimal::from(240),
                }],
                notes: Some("Box dispatch".into()),
                created_by: "Owner".into(),
                workstation: Some("preview".into()),
            },
        ];

        for tr in sample_trades {
            let _ = store.post_trade(tr);
        }

        store
    }

    pub fn load_daybook(&self, date: NaiveDate) -> DaybookSnapshot {
        let base_opening: Decimal = self
            .accounts
            .iter()
            .filter(|a| {
                matches!(
                    a.subtype,
                    AccountSubtype::Cash | AccountSubtype::Bank | AccountSubtype::Upi
                )
            })
            .map(|a| {
                if a.opening_side == BalanceSide::Dr {
                    a.opening_balance
                } else {
                    -a.opening_balance
                }
            })
            .sum();

        let prior_net: Decimal = self
            .vouchers
            .iter()
            .filter(|v| v.status == VoucherStatus::Posted && v.voucher_date < date)
            .flat_map(|v| v.entries.iter())
            .filter(|e| {
                self.accounts.iter().any(|a| {
                    a.id == e.account_id
                        && matches!(
                            a.subtype,
                            AccountSubtype::Cash | AccountSubtype::Bank | AccountSubtype::Upi
                        )
                })
            })
            .map(|e| e.debit - e.credit)
            .sum();

        let mut day_vouchers: Vec<Voucher> = self
            .vouchers
            .iter()
            .filter(|v| v.voucher_date == date && v.voucher_type != VoucherType::Journal)
            .cloned()
            .collect();
        day_vouchers.reverse();

        let mut summary = summarize_daybook(base_opening + prior_net, &day_vouchers);
        let mut cash_net = Decimal::ZERO;
        let mut upi_net = Decimal::ZERO;
        let mut bank_net = Decimal::ZERO;
        for v in self.vouchers.iter().filter(|v| {
            v.status == VoucherStatus::Posted
                && v.voucher_date == date
                && v.voucher_type == VoucherType::Journal
        }) {
            for e in &v.entries {
                let net = e.debit - e.credit;
                if net.is_zero() {
                    continue;
                }
                if let Some(acc) = self.accounts.iter().find(|a| a.id == e.account_id) {
                    match acc.subtype {
                        AccountSubtype::Cash => cash_net += net,
                        AccountSubtype::Upi => upi_net += net,
                        AccountSubtype::Bank => bank_net += net,
                        _ => {}
                    }
                }
            }
        }
        for (slot, net) in [
            (&mut summary.cash_net, cash_net),
            (&mut summary.upi_net, upi_net),
            (&mut summary.bank_net, bank_net),
        ] {
            if !net.is_zero() {
                *slot += net;
                if net > Decimal::ZERO {
                    summary.total_receipts += net;
                } else {
                    summary.total_payments += -net;
                }
                summary.closing_balance += net;
            }
        }
        summary.total_receipts = summary.total_receipts.round_dp(2);
        summary.total_payments = summary.total_payments.round_dp(2);
        summary.cash_net = summary.cash_net.round_dp(2);
        summary.upi_net = summary.upi_net.round_dp(2);
        summary.bank_net = summary.bank_net.round_dp(2);
        summary.closing_balance = summary.closing_balance.round_dp(2);
        DaybookSnapshot {
            date,
            firm: self.firm.clone(),
            accounts: self.accounts.clone(),
            parties: self.parties.clone(),
            commodities: self.list_commodities(false),
            vouchers: day_vouchers,
            summary,
        }
    }

    pub fn post_voucher(&mut self, req: NewVoucherRequest) -> Result<Voucher, DbError> {
        let id = Uuid::new_v4();
        let entries = build_balanced_entries(id, &req)?;
        validate_bill_allocations(req.amount, &req.allocations)?;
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
        if let (Some(side), Some(party_id)) = (alloc_side, req.party_id) {
            for alloc in &req.allocations {
                let trade = self
                    .trades
                    .iter()
                    .find(|t| t.id == alloc.trade_id && t.status == TradeStatus::Posted)
                    .ok_or_else(|| DbError::NotFound("Posted bill not found.".into()))?;
                let ob = counts_core::trade_obligations(trade)
                    .into_iter()
                    .find(|(pid, s, _)| *pid == party_id && *s == side)
                    .ok_or_else(|| {
                        DbError::Core(counts_core::CoreError::InvalidVoucher(
                            "Selected bill does not belong to this party / side.".into(),
                        ))
                    })?;
                let already: Decimal = self
                    .bill_allocations
                    .iter()
                    .filter(|a| {
                        a.trade_id == alloc.trade_id
                            && a.side == side
                            && self
                                .vouchers
                                .iter()
                                .any(|v| v.id == a.voucher_id && v.status == VoucherStatus::Posted)
                    })
                    .map(|a| a.amount)
                    .sum();
                if alloc.amount.round_dp(2) > (ob.2 - already).round_dp(2) {
                    return Err(DbError::Core(counts_core::CoreError::InvalidVoucher(
                        "Allocation exceeds remaining bill balance.".into(),
                    )));
                }
            }
        }

        let prefix = req.voucher_type.prefix().to_string();
        let next = self.seq.entry(prefix.clone()).or_insert(0);
        *next += 1;

        let voucher = Voucher {
            id,
            firm_id: self.firm.id,
            voucher_no: *next,
            voucher_prefix: prefix,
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
            created_at: Utc::now(),
            entries,
        };
        if let (Some(side), Some(party_id)) = (alloc_side, req.party_id) {
            for alloc in &req.allocations {
                self.bill_allocations.push(BillAllocationRecord {
                    voucher_id: id,
                    trade_id: alloc.trade_id,
                    party_id,
                    side,
                    amount: alloc.amount.round_dp(2),
                });
            }
        }
        self.vouchers.push(voucher.clone());
        self.record_audit(
            "voucher",
            Some(voucher.id),
            "create",
            &voucher.created_by,
            voucher.workstation.as_deref(),
            format!(
                "{{\"voucher_no\":\"{}\",\"type\":\"{}\",\"amount\":\"{}\"}}",
                voucher.display_number(),
                voucher.voucher_type.as_str(),
                voucher.amount
            ),
        );
        Ok(voucher)
    }

    pub fn post_manual_journal(&mut self, req: ManualJournalRequest) -> Result<Voucher, DbError> {
        let id = Uuid::new_v4();
        let (entries, amount) = build_manual_journal_entries(id, &req)?;
        let prefix = VoucherType::Journal.prefix().to_string();
        let next = self.seq.entry(prefix.clone()).or_insert(0);
        *next += 1;
        let first_party = entries.iter().find_map(|e| e.party_id);

        let voucher = Voucher {
            id,
            firm_id: self.firm.id,
            voucher_no: *next,
            voucher_prefix: prefix,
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
            created_at: Utc::now(),
            entries,
        };
        self.vouchers.push(voucher.clone());
        self.record_audit(
            "journal",
            Some(voucher.id),
            "create",
            &voucher.created_by,
            voucher.workstation.as_deref(),
            format!(
                "{{\"voucher_no\":\"{}\",\"amount\":\"{}\",\"lines\":{}}}",
                voucher.display_number(),
                voucher.amount,
                voucher.entries.len()
            ),
        );
        Ok(voucher)
    }

    pub fn load_vouchers_range(
        &self,
        types: &[VoucherType],
        from_date: NaiveDate,
        to_date: NaiveDate,
    ) -> Vec<Voucher> {
        let mut out: Vec<Voucher> = self
            .vouchers
            .iter()
            .filter(|v| {
                v.voucher_date >= from_date
                    && v.voucher_date <= to_date
                    && types.contains(&v.voucher_type)
            })
            .cloned()
            .collect();
        out.sort_by(|a, b| {
            b.voucher_date
                .cmp(&a.voucher_date)
                .then_with(|| b.created_at.cmp(&a.created_at))
                .then_with(|| b.voucher_no.cmp(&a.voucher_no))
        });
        out
    }

    pub fn void_voucher(&mut self, voucher_id: Uuid, reason: &str) -> Result<(), DbError> {
        self.void_voucher_as(voucher_id, reason, "preview", None)
    }

    pub fn void_voucher_as(
        &mut self,
        voucher_id: Uuid,
        reason: &str,
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<(), DbError> {
        if self.trades.iter().any(|t| t.voucher_id == Some(voucher_id)) {
            return Err(DbError::Core(counts_core::CoreError::InvalidVoucher(
                "This voucher belongs to a Purchase/Sale bill. Void it from the Purchase or Sale screen.".into(),
            )));
        }
        if self.credit_notes.iter().any(|n| n.voucher_id == Some(voucher_id)) {
            return Err(DbError::Core(counts_core::CoreError::InvalidVoucher(
                "This voucher belongs to a Credit/Debit Note. Void it from the Credit Notes screen.".into(),
            )));
        }
        if self.dispatches.iter().any(|d| d.voucher_id == Some(voucher_id)) {
            return Err(DbError::Core(counts_core::CoreError::InvalidVoucher(
                "This voucher belongs to a Vehicle Dispatch. Void it from the Dispatch screen.".into(),
            )));
        }
        let v = self
            .vouchers
            .iter_mut()
            .find(|v| v.id == voucher_id && v.status == VoucherStatus::Posted)
            .ok_or_else(|| DbError::NotFound("Posted voucher not found".into()))?;
        v.status = VoucherStatus::Voided;
        v.void_reason = Some(reason.trim().to_string());
        let no = v.display_number();
        self.record_audit(
            "voucher",
            Some(voucher_id),
            "void",
            actor,
            workstation,
            format!("{{\"voucher_no\":\"{no}\",\"reason\":\"{}\"}}", escape_json(reason.trim())),
        );
        Ok(())
    }

    pub fn fetch_party_summaries(&self, include_archived: bool) -> Vec<PartyBalanceSummary> {
        let mut out = Vec::new();
        for party in &self.parties {
            if !include_archived && !party.is_active {
                continue;
            }
            let mut total_debit = Decimal::ZERO;
            let mut total_credit = Decimal::ZERO;
            let mut entry_count = 0usize;
            for v in &self.vouchers {
                if v.status != VoucherStatus::Posted {
                    continue;
                }
                let mut touched = false;
                for e in &v.entries {
                    if e.party_id == Some(party.id) {
                        total_debit += e.debit;
                        total_credit += e.credit;
                        touched = true;
                    }
                }
                if touched {
                    entry_count += 1;
                }
            }
            out.push(PartyBalanceSummary::from_totals(
                party.clone(),
                total_debit,
                total_credit,
                entry_count,
            ));
        }
        out.sort_by(|a, b| {
            b.party
                .is_active
                .cmp(&a.party.is_active)
                .then_with(|| a.party.name.to_lowercase().cmp(&b.party.name.to_lowercase()))
        });
        out
    }

    pub fn load_party_statement(
        &self,
        party_id: Uuid,
        from_date: NaiveDate,
        to_date: NaiveDate,
    ) -> Result<PartyStatement, DbError> {
        let party = self
            .parties
            .iter()
            .find(|p| p.id == party_id)
            .cloned()
            .ok_or_else(|| DbError::NotFound("Party not found".into()))?;

        let base_opening = signed_amount(party.opening_balance, party.opening_side);
        let mut prior_net = Decimal::ZERO;
        let mut raw_entries = Vec::new();

        let mut sorted: Vec<&Voucher> = self.vouchers.iter().collect();
        sorted.sort_by_key(|v| (v.voucher_date, v.created_at, v.voucher_no));

        for v in sorted {
            for e in &v.entries {
                if e.party_id != Some(party_id) {
                    continue;
                }
                if v.voucher_date < from_date {
                    if v.status == VoucherStatus::Posted {
                        prior_net += e.debit - e.credit;
                    }
                } else if v.voucher_date <= to_date {
                    let trade_details = self
                        .trades
                        .iter()
                        .find(|t| t.voucher_id == Some(v.id))
                        .map(|t| TradeLedgerDetail {
                            trade_mode: t.trade_mode,
                            bill_no: t.display_number(),
                            lines: t.lines.clone(),
                            charges: t.charges.clone(),
                            notes: t.notes.clone(),
                        });
                    raw_entries.push(RawPartyEntry {
                        voucher_id: v.id,
                        date: v.voucher_date,
                        voucher_no: v.display_number(),
                        voucher_type: v.voucher_type,
                        payment_mode: v.payment_mode,
                        reference_no: v.reference_no.clone(),
                        narration: v.narration.clone(),
                        notes: v.notes.clone(),
                        trade_details,
                        debit: e.debit,
                        credit: e.credit,
                        status: v.status,
                    });
                }
            }
        }

        Ok(build_party_statement(
            party,
            from_date,
            to_date,
            base_opening + prior_net,
            raw_entries,
        ))
    }

    pub fn create_party(&mut self, req: NewPartyRequest) -> Party {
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
        )
        .expect("valid quick party")
    }

    pub fn upsert_party(
        &mut self,
        party_id: Option<Uuid>,
        req: PartyFormRequest,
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

        let party = match party_id {
            None => {
                let p = Party {
                    id: Uuid::new_v4(),
                    firm_id: self.firm.id,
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
                    created_at: Utc::now(),
                };
                self.parties.push(p.clone());
                p
            }
            Some(id) => {
                let p = self
                    .parties
                    .iter_mut()
                    .find(|p| p.id == id)
                    .ok_or_else(|| DbError::NotFound("Party not found".into()))?;
                p.code = code;
                p.name = name.to_string();
                p.party_type = req.party_type;
                p.village_or_city = req.village_or_city;
                p.phone = req.phone;
                p.gstin = req.gstin;
                p.opening_balance = req.opening_balance.abs().round_dp(2);
                p.opening_side = req.opening_side;
                p.credit_limit = req.credit_limit.map(|d| d.abs().round_dp(2));
                p.notes = req.notes;
                p.clone()
            }
        };
        self.parties.sort_by_key(|a| a.name.to_lowercase());
        self.sync_control_account_openings();
        Ok(party)
    }

    fn sync_control_account_openings(&mut self) {
        let mut recv_net = Decimal::ZERO;
        let mut pay_net = Decimal::ZERO;
        for p in &self.parties {
            let signed = signed_amount(p.opening_balance, p.opening_side);
            if matches!(
                p.party_type,
                PartyType::Buyer | PartyType::Customer | PartyType::Trader
            ) {
                recv_net += signed;
            } else {
                pay_net += signed;
            }
        }
        for acc in &mut self.accounts {
            let net = match acc.subtype {
                AccountSubtype::Receivable => recv_net,
                AccountSubtype::Payable => pay_net,
                _ => continue,
            };
            acc.opening_balance = net.abs().round_dp(2);
            acc.opening_side = if net >= Decimal::ZERO {
                BalanceSide::Dr
            } else {
                BalanceSide::Cr
            };
        }
    }

    pub fn set_party_active(&mut self, party_id: Uuid, active: bool) -> Result<(), DbError> {
        let p = self
            .parties
            .iter_mut()
            .find(|p| p.id == party_id)
            .ok_or_else(|| DbError::NotFound("Party not found".into()))?;
        p.is_active = active;
        Ok(())
    }

    pub fn list_commodities(&self, include_archived: bool) -> Vec<Commodity> {
        let mut out: Vec<Commodity> = self
            .commodities
            .iter()
            .filter(|c| include_archived || c.is_active)
            .cloned()
            .collect();
        out.sort_by(|a, b| {
            b.is_active
                .cmp(&a.is_active)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        out
    }

    pub fn upsert_commodity_as(
        &mut self,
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
            .as_deref()
            .map(|c| c.trim().to_uppercase())
            .filter(|c| !c.is_empty());
        let dup = self.commodities.iter().any(|c| {
            c.name.eq_ignore_ascii_case(name) && Some(c.id) != commodity_id
        });
        if dup {
            return Err(DbError::Core(counts_core::CoreError::InvalidVoucher(
                format!("Fruit '{name}' already exists."),
            )));
        }
        let default_rate = req.default_rate.max(Decimal::ZERO).round_dp(2);
        let gst_rate = req.gst_rate_pct.max(Decimal::ZERO).round_dp(2);
        let hsn_code = req
            .hsn_code
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let notes = req
            .notes
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        let (saved, action) = match commodity_id {
            None => {
                let c = Commodity {
                    id: Uuid::new_v4(),
                    firm_id: self.firm.id,
                    code,
                    name: name.to_string(),
                    unit: req.unit,
                    default_rate,
                    hsn_code,
                    gst_rate_pct: gst_rate,
                    notes,
                    is_active: true,
                };
                self.commodities.push(c.clone());
                (c, "create")
            }
            Some(id) => {
                let c = self
                    .commodities
                    .iter_mut()
                    .find(|c| c.id == id)
                    .ok_or_else(|| DbError::NotFound("Fruit not found".into()))?;
                c.code = code;
                c.name = name.to_string();
                c.unit = req.unit;
                c.default_rate = default_rate;
                c.hsn_code = hsn_code;
                c.gst_rate_pct = gst_rate;
                c.notes = notes;
                (c.clone(), "update")
            }
        };
        self.record_audit(
            "commodity",
            Some(saved.id),
            action,
            actor,
            workstation,
            format!("{{\"name\":\"{}\",\"unit\":\"{}\"}}", saved.name, saved.unit.as_str()),
        );
        Ok(saved)
    }

    pub fn set_commodity_active_as(
        &mut self,
        commodity_id: Uuid,
        active: bool,
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<(), DbError> {
        let c = self
            .commodities
            .iter_mut()
            .find(|c| c.id == commodity_id)
            .ok_or_else(|| DbError::NotFound("Fruit not found".into()))?;
        c.is_active = active;
        self.record_audit(
            "commodity",
            Some(commodity_id),
            if active { "restore" } else { "archive" },
            actor,
            workstation,
            format!("{{\"is_active\":{active}}}"),
        );
        Ok(())
    }

    pub fn load_trades(&self, date: NaiveDate) -> Vec<Trade> {
        self.load_trades_range(date, date)
    }

    pub fn load_trades_range(&self, from_date: NaiveDate, to_date: NaiveDate) -> Vec<Trade> {
        let mut list: Vec<Trade> = self
            .trades
            .iter()
            .filter(|t| t.trade_date >= from_date && t.trade_date <= to_date)
            .cloned()
            .collect();
        list.sort_by(|a, b| {
            b.trade_date
                .cmp(&a.trade_date)
                .then_with(|| b.created_at.cmp(&a.created_at))
                .then_with(|| b.bill_no.cmp(&a.bill_no))
        });
        list
    }

    pub fn post_trade(&mut self, req: NewTradeRequest) -> Result<Trade, DbError> {
        let find = |st: AccountSubtype| {
            self.accounts
                .iter()
                .find(|a| a.subtype == st)
                .map(|a| a.id)
                .ok_or_else(|| DbError::NotFound(format!("System account '{st:?}' missing")))
        };
        let accs = TradeAccounts {
            receivable_account_id: find(AccountSubtype::Receivable)?,
            payable_account_id: find(AccountSubtype::Payable)?,
            commission_account_id: find(AccountSubtype::CommissionIncome)?,
            sales_account_id: find(AccountSubtype::TradingSales)?,
            purchase_account_id: find(AccountSubtype::TradingPurchase)?,
        };

        let prefix = req.trade_mode.prefix().to_string();
        let next_bill = {
            let e = self.bill_seq.entry(prefix.clone()).or_insert(0);
            *e += 1;
            *e
        };
        let next_v = {
            let e = self.seq.entry(prefix.clone()).or_insert(0);
            *e += 1;
            *e
        };
        let bill_no_str = format!("{prefix}-{next_bill:05}");
        let (voucher, totals) =
            build_trade_voucher(self.firm.id, next_v, &bill_no_str, &req, accs)?;

        let trade = Trade {
            id: Uuid::new_v4(),
            firm_id: self.firm.id,
            bill_no: next_bill,
            bill_prefix: prefix,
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
            created_at: Utc::now(),
            lines: req.lines,
            charges: req.charges,
        };

        self.vouchers.push(voucher);
        self.trades.push(trade.clone());
        self.record_audit(
            "trade",
            Some(trade.id),
            "create",
            &req.created_by,
            req.workstation.as_deref(),
            format!(
                "{{\"bill_no\":\"{}\",\"mode\":\"{}\",\"net_amount\":\"{}\"}}",
                trade.display_number(),
                trade.trade_mode.as_str(),
                trade.net_amount
            ),
        );
        Ok(trade)
    }

    pub fn void_trade(&mut self, trade_id: Uuid, reason: &str) -> Result<(), DbError> {
        self.void_trade_as(trade_id, reason, "preview", None)
    }

    pub fn void_trade_as(
        &mut self,
        trade_id: Uuid,
        reason: &str,
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<(), DbError> {
        if let Some(cn) = self.credit_notes.iter().find(|n| {
            n.original_trade_id == Some(trade_id) && n.status == CreditNoteStatus::Posted
        }) {
            return Err(DbError::Core(counts_core::CoreError::InvalidVoucher(format!(
                "Void credit/debit note {} before voiding this trade.",
                cn.display_number()
            ))));
        }
        let t = self
            .trades
            .iter_mut()
            .find(|t| t.id == trade_id && t.status == TradeStatus::Posted)
            .ok_or_else(|| DbError::NotFound("Posted trade not found".into()))?;
        t.status = TradeStatus::Voided;
        let bill_no = t.display_number();
        if let Some(vid) = t.voucher_id
            && let Some(v) = self.vouchers.iter_mut().find(|v| v.id == vid)
        {
            v.status = VoucherStatus::Voided;
            v.void_reason = Some(reason.trim().to_string());
        }
        self.record_audit(
            "trade",
            Some(trade_id),
            "void",
            actor,
            workstation,
            format!(
                "{{\"bill_no\":\"{bill_no}\",\"reason\":\"{}\"}}",
                escape_json(reason.trim())
            ),
        );
        Ok(())
    }

    pub fn delete_trade_as(
        &mut self,
        trade_id: Uuid,
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<(), DbError> {
        if let Some(cn) = self
            .credit_notes
            .iter()
            .find(|n| n.original_trade_id == Some(trade_id))
        {
            return Err(DbError::Core(counts_core::CoreError::InvalidVoucher(format!(
                "Cannot delete: linked to credit/debit note {}.",
                cn.display_number()
            ))));
        }
        if self.bill_allocations.iter().any(|a| a.trade_id == trade_id) {
            return Err(DbError::Core(counts_core::CoreError::InvalidVoucher(
                "Cannot delete: payment/receipt is allocated to this bill. Delete that voucher first.".into(),
            )));
        }
        if self
            .dispatches
            .iter()
            .any(|d| d.linked_trade_id == Some(trade_id))
        {
            return Err(DbError::Core(counts_core::CoreError::InvalidVoucher(
                "Cannot delete: linked to a Vehicle Dispatch entry.".into(),
            )));
        }
        if self.crate_movements.iter().any(|m| m.trade_id == Some(trade_id)) {
            return Err(DbError::Core(counts_core::CoreError::InvalidVoucher(
                "Cannot delete: linked to a Crate / Box movement.".into(),
            )));
        }
        let pos = self
            .trades
            .iter()
            .position(|t| t.id == trade_id)
            .ok_or_else(|| DbError::NotFound("Trade not found".into()))?;
        let removed = self.trades.remove(pos);
        if let Some(vid) = removed.voucher_id {
            self.vouchers.retain(|v| v.id != vid);
        }
        let bill_no = removed.display_number();
        self.record_audit(
            "trade",
            Some(trade_id),
            "delete",
            actor,
            workstation,
            format!("{{\"bill_no\":\"{bill_no}\",\"net_amount\":\"{}\"}}", removed.net_amount),
        );
        Ok(())
    }

    pub fn load_crate_snapshot(&self, today: NaiveDate) -> CrateSnapshot {
        let party_types: HashMap<Uuid, PartyType> =
            self.parties.iter().map(|p| (p.id, p.party_type)).collect();
        let mut movements = self.crate_movements.clone();
        movements.reverse();
        let balances = compute_party_crate_balances(&movements, &self.crate_types, &party_types);
        let summary = summarize_crates(&balances, &movements, today);
        CrateSnapshot {
            crate_types: self.crate_types.clone(),
            movements,
            balances,
            summary,
        }
    }

    pub fn create_crate_type(&mut self, req: CrateTypeFormRequest) -> Result<CrateType, DbError> {
        let code = req.code.trim().to_uppercase();
        let name = req.name.trim();
        if code.is_empty() || name.is_empty() {
            return Err(DbError::Core(counts_core::CoreError::MissingField(
                "crate type code and name",
            )));
        }
        let rate = req.deposit_rate.max(Decimal::ZERO).round_dp(2);
        if let Some(existing) = self.crate_types.iter_mut().find(|c| c.code == code) {
            existing.name = name.to_string();
            existing.deposit_rate = rate;
            existing.is_active = true;
            return Ok(existing.clone());
        }
        let ct = CrateType {
            id: Uuid::new_v4(),
            firm_id: self.firm.id,
            code,
            name: name.to_string(),
            deposit_rate: rate,
            is_active: true,
        };
        self.crate_types.push(ct.clone());
        self.crate_types.sort_by_key(|a| a.name.to_lowercase());
        Ok(ct)
    }

    pub fn post_crate_movement(
        &mut self,
        req: NewCrateMovementRequest,
    ) -> Result<CrateMovement, DbError> {
        if req.quantity <= 0 {
            return Err(DbError::Core(counts_core::CoreError::NonPositiveAmount));
        }
        self.crate_seq += 1;
        let cm = CrateMovement {
            id: Uuid::new_v4(),
            firm_id: self.firm.id,
            movement_no: self.crate_seq,
            movement_prefix: "CR".to_string(),
            movement_date: req.movement_date,
            party_id: req.party_id,
            party_name: req.party_name,
            crate_type_id: req.crate_type_id,
            crate_type_name: req.crate_type_name,
            movement_type: req.movement_type,
            quantity: req.quantity,
            deposit_rate: req.deposit_rate.max(Decimal::ZERO).round_dp(2),
            trade_id: req.trade_id,
            notes: req.notes.trim().to_string(),
            status: CrateMovementStatus::Posted,
            void_reason: None,
            created_by: req.created_by,
            workstation: req.workstation,
            created_at: Utc::now(),
        };
        self.crate_movements.push(cm.clone());
        self.record_audit(
            "crate_movement",
            Some(cm.id),
            "create",
            &cm.created_by,
            cm.workstation.as_deref(),
            format!(
                "{{\"movement_no\":\"{}\",\"type\":\"{}\",\"qty\":{}}}",
                cm.display_number(),
                cm.movement_type.as_str(),
                cm.quantity
            ),
        );
        Ok(cm)
    }

    pub fn void_crate_movement(&mut self, movement_id: Uuid, reason: &str) -> Result<(), DbError> {
        self.void_crate_movement_as(movement_id, reason, "preview", None)
    }

    pub fn void_crate_movement_as(
        &mut self,
        movement_id: Uuid,
        reason: &str,
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<(), DbError> {
        let m = self
            .crate_movements
            .iter_mut()
            .find(|m| m.id == movement_id && m.status == CrateMovementStatus::Posted)
            .ok_or_else(|| DbError::NotFound("Posted crate movement not found".into()))?;
        m.status = CrateMovementStatus::Voided;
        m.void_reason = Some(reason.trim().to_string());
        let no = m.display_number();
        self.record_audit(
            "crate_movement",
            Some(movement_id),
            "void",
            actor,
            workstation,
            format!(
                "{{\"movement_no\":\"{no}\",\"reason\":\"{}\"}}",
                escape_json(reason.trim())
            ),
        );
        Ok(())
    }

    pub fn upsert_party_as(
        &mut self,
        party_id: Option<Uuid>,
        req: PartyFormRequest,
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<Party, DbError> {
        let saved = self.upsert_party(party_id, req)?;
        self.record_audit(
            "party",
            Some(saved.id),
            if party_id.is_some() { "update" } else { "create" },
            actor,
            workstation,
            format!("{{\"name\":\"{}\"}}", escape_json(&saved.name)),
        );
        Ok(saved)
    }

    pub fn set_party_active_as(
        &mut self,
        party_id: Uuid,
        active: bool,
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<(), DbError> {
        self.set_party_active(party_id, active)?;
        self.record_audit(
            "party",
            Some(party_id),
            if active { "restore" } else { "archive" },
            actor,
            workstation,
            format!("{{\"is_active\":{active}}}"),
        );
        Ok(())
    }

    pub fn update_firm(&mut self, firm: Firm) {
        self.firm = firm;
    }

    pub fn update_firm_as(&mut self, firm: Firm, actor: &str, workstation: Option<&str>) {
        self.firm = firm;
        self.record_audit(
            "firm",
            Some(self.firm.id),
            "update",
            actor,
            workstation,
            format!(
                "{{\"arhat_pct\":\"{}\",\"mandi_tax_pct\":\"{}\"}}",
                self.firm.default_arhat_pct, self.firm.default_mandi_tax_pct
            ),
        );
    }

    pub fn has_any_users(&self) -> bool {
        self.users
            .iter()
            .any(|(u, _)| u.username.to_lowercase() != "root")
    }

    pub fn bootstrap_root(
        &mut self,
        username: &str,
        display_name: &str,
        password: &str,
    ) -> Result<UserAccount, DbError> {
        if self.has_any_users() {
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
        if uname == "root" {
            return Err(DbError::Auth("Username 'root' is reserved.".into()));
        }
        let dname = if display_name.trim().is_empty() {
            "Administrator".to_string()
        } else {
            display_name.trim().to_string()
        };
        let hash = hash_password(password)?;
        let now = Utc::now();
        let user = UserAccount {
            id: Uuid::new_v4(),
            firm_id: self.firm.id,
            username: uname,
            display_name: dname,
            role: UserRole::Admin,
            is_active: true,
            last_login_at: Some(now),
            created_at: now,
        };
        self.users.push((user.clone(), hash));
        self.record_audit(
            "user",
            Some(user.id),
            "bootstrap_root",
            &user.username,
            Some("preview"),
            "{}".into(),
        );
        Ok(user)
    }

    pub fn authenticate(
        &mut self,
        username: &str,
        password: &str,
        workstation: Option<&str>,
    ) -> Result<UserAccount, DbError> {
        let uname = username.trim().to_lowercase();
        let Some((user, hash)) = self
            .users
            .iter_mut()
            .find(|(u, _)| u.username.to_lowercase() == uname)
        else {
            return Err(DbError::Auth("Invalid username or password.".into()));
        };
        if !user.is_active {
            return Err(DbError::Auth("This user account is deactivated.".into()));
        }
        if !verify_password(password, hash) {
            return Err(DbError::Auth("Invalid username or password.".into()));
        }
        user.last_login_at = Some(Utc::now());
        let cloned = user.clone();
        self.record_audit(
            "user",
            Some(cloned.id),
            "login",
            &cloned.username,
            workstation,
            "{}".into(),
        );
        Ok(cloned)
    }

    /// Test-only: switches into a seeded role account without a hardcoded password.
    pub fn authenticate_preview_role(
        &mut self,
        role: UserRole,
        workstation: Option<&str>,
    ) -> Result<UserAccount, DbError> {
        let Some((user, _)) = self
            .users
            .iter_mut()
            .find(|(u, _)| u.role == role && u.is_active)
        else {
            return Err(DbError::NotFound(format!(
                "No active preview user for role '{}'",
                role.as_str()
            )));
        };
        user.last_login_at = Some(Utc::now());
        let cloned = user.clone();
        self.record_audit(
            "user",
            Some(cloned.id),
            "preview_login",
            &cloned.username,
            workstation,
            format!("{{\"role\":\"{}\"}}", role.as_str()),
        );
        Ok(cloned)
    }

    pub fn list_users(&self) -> Vec<UserAccount> {
        let mut out: Vec<UserAccount> = self.users.iter().map(|(u, _)| u.clone()).collect();
        out.sort_by(|a, b| {
            let rank = |r: UserRole| match r {
                UserRole::Root => 0u8,
                UserRole::Admin => 1,
                UserRole::Accountant => 2,
                UserRole::Emp => 3,
            };
            rank(a.role)
                .cmp(&rank(b.role))
                .then_with(|| a.username.to_lowercase().cmp(&b.username.to_lowercase()))
        });
        out
    }

    pub fn create_user(
        &mut self,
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
        if uname == "root" {
            return Err(DbError::Auth("Username 'root' is reserved.".into()));
        }
        if self.users.iter().any(|(u, _)| u.username.to_lowercase() == uname) {
            return Err(DbError::Auth(format!("Username '{uname}' already exists.")));
        }
        let hash = hash_password(&req.password)?;
        let user = UserAccount {
            id: Uuid::new_v4(),
            firm_id: self.firm.id,
            username: uname.clone(),
            display_name: dname.to_string(),
            role: req.role,
            is_active: true,
            last_login_at: None,
            created_at: Utc::now(),
        };
        self.users.push((user.clone(), hash));
        self.record_audit(
            "user",
            Some(user.id),
            "create",
            actor,
            workstation,
            format!(
                "{{\"username\":\"{}\",\"role\":\"{}\"}}",
                escape_json(&uname),
                req.role.as_str()
            ),
        );
        Ok(user)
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
        let (cur_username, cur_role) = self
            .users
            .iter()
            .find(|(u, _)| u.id == user_id)
            .map(|(u, _)| (u.username.clone(), u.role))
            .ok_or_else(|| DbError::NotFound("User not found".into()))?;
        if cur_role == UserRole::Root || cur_username.eq_ignore_ascii_case("root") {
            return Err(DbError::Auth(
                "Cannot modify protected system account.".into(),
            ));
        }
        if let Some((u, _)) = self.users.iter_mut().find(|(u, _)| u.id == user_id) {
            u.display_name = display_name.trim().to_string();
            u.role = role;
            u.is_active = is_active;
        }
        self.record_audit(
            "user",
            Some(user_id),
            "update",
            actor,
            workstation,
            format!("{{\"role\":\"{}\",\"is_active\":{is_active}}}", role.as_str()),
        );
        Ok(())
    }

    pub fn reset_user_password(
        &mut self,
        user_id: Uuid,
        new_password: &str,
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<(), DbError> {
        let Some((u, _)) = self.users.iter().find(|(u, _)| u.id == user_id) else {
            return Err(DbError::NotFound("User not found".into()));
        };
        if u.role == UserRole::Root || u.username.eq_ignore_ascii_case("root") {
            return Err(DbError::Auth(
                "Cannot modify protected system account.".into(),
            ));
        }
        let hash = hash_password(new_password)?;
        if let Some((_, stored_hash)) = self.users.iter_mut().find(|(u, _)| u.id == user_id) {
            *stored_hash = hash;
        }
        self.record_audit(
            "user",
            Some(user_id),
            "password_reset",
            actor,
            workstation,
            "{}".into(),
        );
        Ok(())
    }

    pub fn delete_user(
        &mut self,
        user_id: Uuid,
        actor_id: Uuid,
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<(), DbError> {
        if user_id == actor_id {
            return Err(DbError::Auth(
                "Cannot delete your own currently signed-in account.".into(),
            ));
        }
        let Some(pos) = self.users.iter().position(|(u, _)| u.id == user_id) else {
            return Err(DbError::NotFound("User not found".into()));
        };
        let (target_username, target_role) = {
            let (u, _) = &self.users[pos];
            (u.username.clone(), u.role)
        };
        if target_role == UserRole::Root || target_username.eq_ignore_ascii_case("root") {
            return Err(DbError::Auth(
                "Cannot delete protected system account.".into(),
            ));
        }
        self.users.remove(pos);
        self.record_audit(
            "user",
            Some(user_id),
            "delete",
            actor,
            workstation,
            format!(
                "{{\"username\":\"{}\",\"role\":\"{}\"}}",
                escape_json(&target_username),
                target_role.as_str()
            ),
        );
        Ok(())
    }

    pub fn load_mis_snapshot(&self, from_date: NaiveDate, to_date: NaiveDate) -> MisSnapshot {
        let mut batches = Vec::new();
        let mut total_pkgs = 0i64;
        let mut total_net_weight = Decimal::ZERO;
        let mut active_batches = 0usize;
        let mut commission_gross = Decimal::ZERO;
        let mut total_charges_arhat = Decimal::ZERO;
        let mut direct_sales = Decimal::ZERO;
        let mut direct_purchases = Decimal::ZERO;
        let mut voided_bills = 0usize;

        let mut sorted_trades: Vec<&Trade> = self
            .trades
            .iter()
            .filter(|t| t.trade_date >= from_date && t.trade_date <= to_date)
            .collect();
        sorted_trades.sort_by(|a, b| {
            b.trade_date
                .cmp(&a.trade_date)
                .then_with(|| b.created_at.cmp(&a.created_at))
        });

        for t in sorted_trades {
            if t.status == TradeStatus::Voided {
                voided_bills += 1;
            } else {
                total_charges_arhat += t.total_charges;
                match t.trade_mode {
                    TradeMode::CommissionAgency => commission_gross += t.gross_amount,
                    TradeMode::DirectSale => direct_sales += t.net_amount,
                    TradeMode::DirectPurchase => direct_purchases += t.net_amount,
                }
            }
            for line in &t.lines {
                if t.status == TradeStatus::Posted {
                    active_batches += 1;
                    total_pkgs += line.bags_or_crates as i64;
                    total_net_weight += line.net_weight;
                }
                batches.push(BatchRecord {
                    trade_id: t.id,
                    bill_no: t.display_number(),
                    trade_date: t.trade_date,
                    trade_mode: t.trade_mode,
                    status: t.status,
                    lot_no: line.lot_no.clone(),
                    commodity_name: line.commodity_name.clone(),
                    seller_name: t.seller_name.clone(),
                    buyer_name: t.buyer_name.clone(),
                    bags_or_crates: line.bags_or_crates,
                    gross_weight: line.gross_weight,
                    tare_weight: line.tare_weight,
                    net_weight: line.net_weight,
                    rate: line.rate,
                    line_amount: line.amount,
                });
            }
        }

        let crate_snap = self.load_crate_snapshot(to_date);
        let crate_movements: Vec<CrateMovement> = crate_snap
            .movements
            .into_iter()
            .filter(|m| m.movement_date >= from_date && m.movement_date <= to_date)
            .collect();

        let party_summaries = self.fetch_party_summaries(false);
        let mut total_receivables_dr = Decimal::ZERO;
        let mut total_payables_cr = Decimal::ZERO;
        for ps in party_summaries {
            match ps.closing_side {
                BalanceSide::Dr => total_receivables_dr += ps.closing_balance,
                BalanceSide::Cr => total_payables_cr += ps.closing_balance,
            }
        }

        let mut audit_logs = self.audit_logs.clone();
        audit_logs.reverse();
        audit_logs.truncate(500);

        let summary = MisSummary {
            total_batches: active_batches,
            total_pkgs,
            total_net_weight: total_net_weight.round_dp(3),
            commission_gross,
            total_charges_arhat,
            direct_sales,
            direct_purchases,
            total_receivables_dr,
            total_payables_cr,
            pending_crates: crate_snap.summary.total_pending,
            voided_bills,
            audit_event_count: audit_logs.len(),
        };

        let trades_to_date: Vec<Trade> = self
            .trades
            .iter()
            .filter(|t| t.trade_date <= to_date)
            .cloned()
            .collect();
        let fruit_stock = counts_core::build_fruit_stock(&trades_to_date, &self.commodities);

        MisSnapshot {
            from_date,
            to_date,
            summary,
            batches,
            fruit_stock,
            crate_movements,
            audit_logs,
        }
    }

    pub fn load_day_summary(&self, date: NaiveDate) -> counts_core::DaySummaryReport {
        let daybook = self.load_daybook(date);
        let trades = self.load_trades(date);
        let crates = self.load_crate_snapshot(date);
        counts_core::build_day_summary(
            date,
            &trades,
            &daybook.summary,
            &crates.movements,
            crates.summary.total_pending,
        )
    }

    fn record_audit(
        &mut self,
        entity_type: &str,
        entity_id: Option<Uuid>,
        action: &str,
        actor: &str,
        workstation: Option<&str>,
        details_json: String,
    ) {
        let id = self.next_audit_id;
        self.next_audit_id += 1;
        self.audit_logs.push(AuditLogEntry {
            id,
            entity_type: entity_type.to_string(),
            entity_id,
            action: action.to_string(),
            actor: actor.to_string(),
            workstation: workstation.map(str::to_string),
            details_json,
            created_at: Utc::now(),
        });
    }

    pub fn load_ageing_report(&self, as_of_date: NaiveDate) -> AgeingReport {
        let active_allocs: Vec<BillAllocationRecord> = self
            .bill_allocations
            .iter()
            .filter(|a| {
                self.vouchers.iter().any(|v| {
                    v.id == a.voucher_id
                        && v.status == VoucherStatus::Posted
                        && v.voucher_date <= as_of_date
                }) && self
                    .trades
                    .iter()
                    .any(|t| t.id == a.trade_id && t.status == TradeStatus::Posted)
            })
            .cloned()
            .collect();
        build_ageing_report(as_of_date, &self.trades, &self.parties, &active_allocs)
    }

    pub fn load_financial_reports(
        &self,
        from_date: NaiveDate,
        to_date: NaiveDate,
    ) -> FinancialReportsBundle {
        let mut lines = Vec::new();
        for v in &self.vouchers {
            if v.status != VoucherStatus::Posted || v.voucher_date > to_date {
                continue;
            }
            for e in &v.entries {
                lines.push(PostedEntryLine {
                    voucher_date: v.voucher_date,
                    account_id: e.account_id,
                    party_id: e.party_id,
                    voucher_party_id: v.party_id,
                    debit: e.debit,
                    credit: e.credit,
                });
            }
        }
        build_financial_reports(from_date, to_date, &self.accounts, &self.parties, &lines)
    }

    pub fn load_credit_notes_range(
        &self,
        from_date: NaiveDate,
        to_date: NaiveDate,
    ) -> Vec<CreditNote> {
        let mut out: Vec<CreditNote> = self
            .credit_notes
            .iter()
            .filter(|n| n.note_date >= from_date && n.note_date <= to_date)
            .cloned()
            .collect();
        out.sort_by(|a, b| {
            b.note_date
                .cmp(&a.note_date)
                .then_with(|| b.created_at.cmp(&a.created_at))
                .then_with(|| b.note_no.cmp(&a.note_no))
        });
        out
    }

    pub fn post_credit_note(&mut self, req: NewCreditNoteRequest) -> Result<CreditNote, DbError> {
        let amt = req.amount.round_dp(2);
        if amt <= Decimal::ZERO {
            return Err(DbError::Core(counts_core::CoreError::NonPositiveAmount));
        }

        let find_acc = |st: AccountSubtype| {
            self.accounts
                .iter()
                .find(|a| a.subtype == st)
                .map(|a| a.id)
                .ok_or_else(|| DbError::NotFound(format!("System account '{st:?}' missing")))
        };
        let sales_acc = find_acc(AccountSubtype::TradingSales)?;
        let recv_acc = find_acc(AccountSubtype::Receivable)?;
        let pur_acc = find_acc(AccountSubtype::TradingPurchase)?;
        let pay_acc = find_acc(AccountSubtype::Payable)?;

        let prefix = req.note_type.prefix().to_string();
        let voucher_id = Uuid::new_v4();
        let entries =
            build_credit_note_entries(voucher_id, &req, sales_acc, recv_acc, pur_acc, pay_acc)?;

        let side = req.note_type.bill_side();
        let mut resolved_bill_no = req
            .original_bill_no
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);

        if let Some(tid) = req.original_trade_id {
            let t = self
                .trades
                .iter()
                .find(|t| t.id == tid && t.status == TradeStatus::Posted)
                .ok_or_else(|| DbError::NotFound("Posted bill not found.".into()))?;
            let totals = counts_core::compute_trade_totals(t.trade_mode, &t.lines, &t.charges);
            let bill_amt = match (t.trade_mode, side) {
                (TradeMode::DirectSale | TradeMode::CommissionAgency, BillSide::Receivable)
                    if t.buyer_party_id == Some(req.party_id) =>
                {
                    totals.buyer_net
                }
                (TradeMode::DirectPurchase | TradeMode::CommissionAgency, BillSide::Payable)
                    if t.seller_party_id == Some(req.party_id) =>
                {
                    totals.seller_net
                }
                _ => {
                    return Err(DbError::Core(counts_core::CoreError::InvalidVoucher(
                        "Selected bill does not belong to this party / note side.".into(),
                    )));
                }
            };
            let already: Decimal = self
                .bill_allocations
                .iter()
                .filter(|a| {
                    a.trade_id == tid
                        && a.side == side
                        && self
                            .vouchers
                            .iter()
                            .any(|v| v.id == a.voucher_id && v.status == VoucherStatus::Posted)
                })
                .map(|a| a.amount)
                .sum();
            let remaining = (bill_amt - already).round_dp(2);
            if amt > remaining {
                return Err(DbError::Core(counts_core::CoreError::InvalidVoucher(
                    "Note amount exceeds remaining bill balance.".into(),
                )));
            }
            resolved_bill_no = Some(t.display_number());
        }

        let next_no = {
            let e = self.cn_seq.entry(prefix.clone()).or_insert(0);
            *e += 1;
            *e
        };
        let next_vno = {
            let e = self.seq.entry(prefix.clone()).or_insert(0);
            *e += 1;
            *e
        };
        let now = Utc::now();
        let narration = match (&resolved_bill_no, req.reason.trim().is_empty()) {
            (Some(bn), false) => format!("{} — {bn} ({})", req.note_type.label(), req.reason.trim()),
            (Some(bn), true) => format!("{} — {bn}", req.note_type.label()),
            (None, false) => format!("{} — {}", req.note_type.label(), req.reason.trim()),
            (None, true) => req.note_type.label().to_string(),
        };

        self.vouchers.push(Voucher {
            id: voucher_id,
            firm_id: self.firm.id,
            voucher_no: next_vno,
            voucher_prefix: prefix.clone(),
            voucher_date: req.note_date,
            voucher_type: VoucherType::Journal,
            payment_mode: PaymentMode::Mixed,
            party_id: Some(req.party_id),
            party_name_snap: Some(req.party_name.clone()),
            amount: amt,
            reference_no: resolved_bill_no.clone(),
            narration,
            notes: req.notes.trim().to_string(),
            status: VoucherStatus::Posted,
            void_reason: None,
            created_by: req.created_by.clone(),
            workstation: req.workstation.clone(),
            created_at: now,
            entries,
        });

        if let Some(tid) = req.original_trade_id {
            self.bill_allocations.push(BillAllocationRecord {
                voucher_id,
                trade_id: tid,
                party_id: req.party_id,
                side,
                amount: amt,
            });
        }

        let note = CreditNote {
            id: Uuid::new_v4(),
            firm_id: self.firm.id,
            note_no: next_no,
            note_prefix: prefix,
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
        };
        self.record_audit(
            "credit_note",
            Some(note.id),
            "create",
            &note.created_by,
            note.workstation.as_deref(),
            format!("{{\"note_no\":\"{}\",\"amount\":\"{}\"}}", note.display_number(), note.amount),
        );
        self.credit_notes.push(note.clone());
        Ok(note)
    }

    pub fn void_credit_note(&mut self, note_id: Uuid, reason: &str) -> Result<(), DbError> {
        let idx = self
            .credit_notes
            .iter()
            .position(|n| n.id == note_id && n.status == CreditNoteStatus::Posted)
            .ok_or_else(|| DbError::NotFound("Posted credit/debit note not found".into()))?;
        self.credit_notes[idx].status = CreditNoteStatus::Voided;
        self.credit_notes[idx].void_reason = Some(reason.trim().to_string());
        if let Some(vid) = self.credit_notes[idx].voucher_id
            && let Some(v) = self.vouchers.iter_mut().find(|v| v.id == vid)
        {
            v.status = VoucherStatus::Voided;
            v.void_reason = Some(reason.trim().to_string());
        }
        Ok(())
    }

    pub fn load_dispatches_range(&self, from_date: NaiveDate, to_date: NaiveDate) -> Vec<Dispatch> {
        let mut out: Vec<Dispatch> = self
            .dispatches
            .iter()
            .filter(|d| d.dispatch_date >= from_date && d.dispatch_date <= to_date)
            .cloned()
            .collect();
        out.sort_by(|a, b| {
            b.dispatch_date
                .cmp(&a.dispatch_date)
                .then_with(|| b.created_at.cmp(&a.created_at))
                .then_with(|| b.dispatch_no.cmp(&a.dispatch_no))
        });
        out
    }

    pub fn post_dispatch(&mut self, req: NewDispatchRequest) -> Result<Dispatch, DbError> {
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
        let mut voucher_id = None;
        let now = Utc::now();

        self.dispatch_seq += 1;
        let next_no = self.dispatch_seq;

        if should_post_voucher {
            let find = |st: AccountSubtype| {
                self.accounts
                    .iter()
                    .find(|a| a.subtype == st)
                    .map(|a| a.id)
                    .ok_or_else(|| DbError::NotFound(format!("System account '{st:?}' missing")))
            };
            let freight_acc = find(AccountSubtype::Freight)?;
            let hamali_acc = find(AccountSubtype::HamaliExpense)?;
            let cash_st = match req.payment_mode {
                PaymentMode::Upi => AccountSubtype::Upi,
                PaymentMode::BankTransfer | PaymentMode::Cheque => AccountSubtype::Bank,
                PaymentMode::Cash | PaymentMode::Mixed => AccountSubtype::Cash,
            };
            let cash_acc = find(cash_st).or_else(|_| find(AccountSubtype::Cash))?;
            let pay_acc = find(AccountSubtype::Payable)?;

            let vid = Uuid::new_v4();
            let (entries, total) =
                build_dispatch_entries(vid, &req, freight_acc, hamali_acc, cash_acc, pay_acc)?;
            if !entries.is_empty() {
                let next_vno = {
                    let e = self.seq.entry("LR".to_string()).or_insert(0);
                    *e += 1;
                    *e
                };
                self.vouchers.push(Voucher {
                    id: vid,
                    firm_id: self.firm.id,
                    voucher_no: next_vno,
                    voucher_prefix: "LR".to_string(),
                    voucher_date: req.dispatch_date,
                    voucher_type: VoucherType::Journal,
                    payment_mode: req.payment_mode,
                    party_id: req.transporter_party_id,
                    party_name_snap: req.transporter_name.clone(),
                    amount: total,
                    reference_no: Some(vehicle_no.clone()),
                    narration: format!(
                        "LR-{next_no:05} · Vehicle {vehicle_no} ({} -> {})",
                        req.origin.trim(),
                        req.destination.trim()
                    ),
                    notes: req.notes.trim().to_string(),
                    status: VoucherStatus::Posted,
                    void_reason: None,
                    created_by: req.created_by.clone(),
                    workstation: req.workstation.clone(),
                    created_at: now,
                    entries,
                });
                voucher_id = Some(vid);
            }
        }

        let dispatch = Dispatch {
            id: Uuid::new_v4(),
            firm_id: self.firm.id,
            dispatch_no: next_no,
            dispatch_prefix: "LR".to_string(),
            dispatch_date: req.dispatch_date,
            vehicle_no,
            transporter_party_id: req.transporter_party_id,
            transporter_name: req.transporter_name,
            driver_name: req.driver_name.trim().to_string(),
            driver_phone: req.driver_phone.trim().to_string(),
            origin: req.origin.trim().to_string(),
            destination: req.destination.trim().to_string(),
            linked_trade_id: req.linked_trade_id,
            linked_bill_no: req.linked_bill_no,
            pkgs_count: pkgs,
            weight_kg: weight,
            freight_amount: freight,
            hamali_amount: hamali,
            advance_paid: advance,
            payment_mode: req.payment_mode,
            voucher_id,
            notes: req.notes.trim().to_string(),
            status: DispatchStatus::Dispatched,
            void_reason: None,
            created_by: req.created_by,
            workstation: req.workstation,
            created_at: now,
        };
        self.dispatches.push(dispatch.clone());
        Ok(dispatch)
    }

    pub fn update_dispatch_status(
        &mut self,
        dispatch_id: Uuid,
        status: DispatchStatus,
    ) -> Result<(), DbError> {
        if status == DispatchStatus::Voided {
            return self.void_dispatch(dispatch_id, "Marked voided");
        }
        let d = self
            .dispatches
            .iter_mut()
            .find(|d| d.id == dispatch_id && d.status != DispatchStatus::Voided)
            .ok_or_else(|| DbError::NotFound("Active dispatch not found".into()))?;
        d.status = status;
        Ok(())
    }

    pub fn void_dispatch(&mut self, dispatch_id: Uuid, reason: &str) -> Result<(), DbError> {
        let idx = self
            .dispatches
            .iter()
            .position(|d| d.id == dispatch_id && d.status != DispatchStatus::Voided)
            .ok_or_else(|| DbError::NotFound("Active dispatch not found".into()))?;
        self.dispatches[idx].status = DispatchStatus::Voided;
        self.dispatches[idx].void_reason = Some(reason.trim().to_string());
        if let Some(vid) = self.dispatches[idx].voucher_id
            && let Some(v) = self.vouchers.iter_mut().find(|v| v.id == vid)
        {
            v.status = VoucherStatus::Voided;
            v.void_reason = Some(reason.trim().to_string());
        }
        Ok(())
    }
}

fn escape_json(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_daybook_balances_correctly() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        let store = MemoryStore::with_sample_data(today);
        let snap = store.load_daybook(today);
        // Opening: 85000 + 145000 = 230000
        // Receipts: 42500 + 18750 = 61250
        // Payments: 31200, Advances: 5000
        // Closing: 230000 + 61250 - 31200 - 5000 = 255050
        assert_eq!(snap.summary.opening_balance, Decimal::from(230000));
        assert_eq!(snap.summary.total_receipts, Decimal::from(61250));
        assert_eq!(snap.summary.total_payments, Decimal::from(31200));
        assert_eq!(snap.summary.total_advances, Decimal::from(5000));
        assert_eq!(snap.summary.closing_balance, Decimal::from(255050));
        // Journal trade vouchers are excluded from Cashbook/Daybook rows
        assert_eq!(snap.summary.posted_count, 4);
    }

    #[test]
    fn party_ledger_summaries_and_statement() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        let store = MemoryStore::with_sample_data(today);
        let summaries = store.fetch_party_summaries(false);
        assert_eq!(summaries.len(), 4);

        // Fresh Mart: opening Dr 95,000 - receipt Cr 42,500 + commission bill Dr (28000+9750+378=38128) = Dr 90,628
        let buyer = summaries
            .iter()
            .find(|s| s.party.name == "Fresh Mart")
            .unwrap();
        assert_eq!(buyer.closing_balance, Decimal::from(90628));
        assert_eq!(buyer.closing_side, BalanceSide::Dr);
        assert!(buyer.over_credit_limit);

        let stmt = store
            .load_party_statement(buyer.party.id, today, today)
            .unwrap();
        assert_eq!(stmt.opening_balance, Decimal::from(95000));
        assert_eq!(stmt.closing_balance, Decimal::from(90628));
        assert_eq!(stmt.rows.len(), 2); // 1 cash receipt + 1 trade journal
        assert!(stmt.rows.iter().any(|r| r.is_purchase_or_sale()));
    }

    #[test]
    fn voiding_trade_voids_linked_journal_and_reverts_ledger() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        let mut store = MemoryStore::with_sample_data(today);
        let trades = store.load_trades(today);
        assert_eq!(trades.len(), 2);

        let bill = trades
            .iter()
            .find(|t| t.trade_mode == TradeMode::CommissionAgency)
            .unwrap();
        store.void_trade(bill.id, "Auction cancelled").unwrap();

        let buyer = store
            .fetch_party_summaries(false)
            .into_iter()
            .find(|s| s.party.name == "Fresh Mart")
            .unwrap();
        // Back to opening Dr 95,000 - receipt Cr 42,500 = Dr 52,500
        assert_eq!(buyer.closing_balance, Decimal::from(52500));
    }

    #[test]
    fn sample_crates_track_pending_and_void() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        let mut store = MemoryStore::with_sample_data(today);
        let snap = store.load_crate_snapshot(today);
        // Fresh Mart: 35 issued - 15 returned = 20 PL20 (@ 150 = 3000)
        // Mahesh Agro Traders: 12 APCRT (@ 60 = 720)
        assert_eq!(snap.summary.total_pending, 32);
        assert_eq!(snap.summary.total_deposit_value, Decimal::from(3720));
        assert_eq!(snap.summary.parties_holding, 2);

        let target = snap.movements[0].id;
        store.void_crate_movement(target, "Wrong entry").unwrap();
        let after = store.load_crate_snapshot(today);
        assert_eq!(after.summary.total_pending, 20);
    }

    #[test]
    fn staff_rbac_protects_last_root_and_authenticates() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        let mut store = MemoryStore::with_sample_data(today);
        let users = store.list_users();
        assert_eq!(users.len(), 4);

        let root_user = users.iter().find(|u| u.role == UserRole::Root).unwrap().clone();
        // Cannot modify, reset password, or deactivate/demote the protected root account
        assert!(
            store
                .update_user(root_user.id, "Owner", UserRole::Admin, true, "root", None)
                .is_err()
        );
        assert!(
            store
                .update_user(root_user.id, "Changed", UserRole::Root, true, "root", None)
                .is_err()
        );
        assert!(
            store
                .update_user(root_user.id, "Owner", UserRole::Root, false, "root", None)
                .is_err()
        );
        assert!(
            store
                .reset_user_password(root_user.id, "newpass", "root", None)
                .is_err()
        );
        // Hidden root account uses password 'toor'
        assert!(store.authenticate("root", "root", None).is_err());
        let logged_root = store.authenticate("root", "toor", None).unwrap();
        assert_eq!(logged_root.role, UserRole::Root);

        // Creating a user hashes password with Argon2id and allows login
        let created = store
            .create_user(
                CreateUserRequest {
                    username: "accountant1".into(),
                    display_name: "Senior Accountant".into(),
                    role: UserRole::Accountant,
                    password: "secret".into(),
                },
                "root",
                Some("counter-1"),
            )
            .unwrap();
        let logged_in = store.authenticate("accountant1", "secret", Some("counter-1")).unwrap();
        assert_eq!(logged_in.id, created.id);
        assert_eq!(logged_in.role, UserRole::Accountant);
        assert!(store.authenticate("accountant1", "bad", None).is_err());

        // Deactivating blocks login
        store
            .update_user(created.id, "Senior Accountant", UserRole::Accountant, false, "root", None)
            .unwrap();
        assert!(store.authenticate("accountant1", "secret", None).is_err());

        // Cannot delete self or hidden root, can delete normal staff
        assert!(store.delete_user(created.id, created.id, "accountant1", None).is_err());
        assert!(store.delete_user(root_user.id, created.id, "admin", None).is_err());
        store.delete_user(created.id, root_user.id, "root", None).unwrap();
        assert!(store.authenticate("accountant1", "secret", None).is_err());
    }

    #[test]
    fn mis_snapshot_tracks_all_batches_and_audits() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        let store = MemoryStore::with_sample_data(today);
        let mis = store.load_mis_snapshot(today, today);
        // 2 lines in CommissionAgency bill + 1 line in DirectSale = 3 batches
        assert_eq!(mis.batches.len(), 3);
        assert_eq!(mis.summary.total_batches, 3);
        assert_eq!(mis.summary.total_pkgs, 47); // 20 + 15 + 12
        assert_eq!(mis.summary.pending_crates, 32);
        assert!(mis.summary.audit_event_count >= 9); // 3 crates + 4 vouchers + 2 trades
    }

    #[test]
    fn manages_parties_and_fruits_masters() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        let mut store = MemoryStore::with_sample_data(today);

        // New party types: Customer, Supplier, Transporter, Expenses
        for pt in [
            PartyType::Customer,
            PartyType::Supplier,
            PartyType::Transporter,
            PartyType::Expenses,
        ] {
            let created = store
                .upsert_party_as(
                    None,
                    PartyFormRequest {
                        code: Some(format!("T{}", pt.label().chars().next().unwrap_or('X'))),
                        name: format!("Test {}", pt.label()),
                        party_type: pt,
                        village_or_city: Some("Pune".into()),
                        phone: None,
                        gstin: None,
                        opening_balance: Decimal::ZERO,
                        opening_side: BalanceSide::Dr,
                        credit_limit: None,
                        notes: None,
                    },
                    "admin",
                    Some("counter-1"),
                )
                .unwrap();
            assert_eq!(created.party_type, pt);
        }

        // Fruit catalog CRUD
        let initial = store.list_commodities(false).len();
        assert!(initial >= 6);

        let dragon = store
            .upsert_commodity_as(
                None,
                CommodityFormRequest {
                    code: Some("DF".into()),
                    name: "Dragon Fruit".into(),
                    unit: CommodityUnit::Box,
                    default_rate: Decimal::from(650),
                    hsn_code: Some("0810".into()),
                    gst_rate_pct: Decimal::ZERO,
                    notes: Some("Imported".into()),
                },
                "admin",
                Some("counter-1"),
            )
            .unwrap();
        assert_eq!(dragon.code.as_deref(), Some("DF"));
        assert_eq!(store.list_commodities(false).len(), initial + 1);

        // Duplicate name rejected (case-insensitive)
        assert!(
            store
                .upsert_commodity_as(
                    None,
                    CommodityFormRequest {
                        code: None,
                        name: "dragon fruit".into(),
                        unit: CommodityUnit::Kg,
                        default_rate: Decimal::from(100),
                        hsn_code: None,
                        gst_rate_pct: Decimal::ZERO,
                        notes: None,
                    },
                    "admin",
                    None,
                )
                .is_err()
        );

        // Update fruit
        let updated = store
            .upsert_commodity_as(
                Some(dragon.id),
                CommodityFormRequest {
                    code: Some("DFR".into()),
                    name: "Dragon Fruit (Red)".into(),
                    unit: CommodityUnit::Box,
                    default_rate: Decimal::from(700),
                    hsn_code: Some("0810".into()),
                    gst_rate_pct: Decimal::from(5),
                    notes: None,
                },
                "root",
                None,
            )
            .unwrap();
        assert_eq!(updated.default_rate, Decimal::from(700));
        assert_eq!(updated.code.as_deref(), Some("DFR"));
        assert_eq!(updated.name, "Dragon Fruit (Red)");

        // Archive and restore
        store
            .set_commodity_active_as(dragon.id, false, "admin", None)
            .unwrap();
        assert_eq!(store.list_commodities(false).len(), initial);
        assert_eq!(store.list_commodities(true).len(), initial + 1);
        store
            .set_commodity_active_as(dragon.id, true, "admin", None)
            .unwrap();
        assert_eq!(store.list_commodities(false).len(), initial + 1);
    }

    #[test]
    fn ageing_allocations_and_financial_reports_roundtrip() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        let mut store = MemoryStore::with_sample_data(today);

        let before = store.load_ageing_report(today);
        assert!(!before.open_bills.is_empty());
        let first_rec = before
            .open_bills
            .iter()
            .find(|b| b.side == BillSide::Receivable)
            .unwrap()
            .clone();

        let cash = store
            .accounts
            .iter()
            .find(|a| a.subtype == AccountSubtype::Cash)
            .unwrap()
            .id;
        let recv = store
            .accounts
            .iter()
            .find(|a| a.subtype == AccountSubtype::Receivable)
            .unwrap()
            .id;

        // Over-allocation must fail
        let bad = store.post_voucher(NewVoucherRequest {
            voucher_date: today,
            voucher_type: VoucherType::Receipt,
            payment_mode: PaymentMode::Cash,
            party_id: Some(first_rec.party_id),
            party_name: Some(first_rec.party_name.clone()),
            cash_or_bank_account_id: cash,
            counter_account_id: recv,
            amount: first_rec.outstanding_amount + Decimal::from(500),
            reference_no: None,
            narration: "Too much".into(),
            notes: String::new(),
            allocations: vec![counts_core::BillAllocationInput {
                trade_id: first_rec.trade_id,
                amount: first_rec.outstanding_amount + Decimal::from(100),
            }],
            created_by: "accountant".into(),
            workstation: None,
        });
        assert!(bad.is_err());

        // Partial allocation reduces open bill balance
        let pay_part = Decimal::from(5000).min(first_rec.outstanding_amount);
        let rc = store
            .post_voucher(NewVoucherRequest {
                voucher_date: today,
                voucher_type: VoucherType::Receipt,
                payment_mode: PaymentMode::Cash,
                party_id: Some(first_rec.party_id),
                party_name: Some(first_rec.party_name.clone()),
                cash_or_bank_account_id: cash,
                counter_account_id: recv,
                amount: pay_part,
                reference_no: None,
                narration: "Partial bill settlement".into(),
                notes: String::new(),
                allocations: vec![counts_core::BillAllocationInput {
                    trade_id: first_rec.trade_id,
                    amount: pay_part,
                }],
                created_by: "accountant".into(),
                workstation: None,
            })
            .unwrap();

        let after_pay = store.load_ageing_report(today);
        let expected_rec = before.summary.total_receivable - pay_part;
        assert_eq!(after_pay.summary.total_receivable, expected_rec);

        // Voiding that receipt restores full bill outstanding
        store.void_voucher(rc.id, "Mistake").unwrap();
        let after_void = store.load_ageing_report(today);
        assert_eq!(after_void.summary.total_receivable, before.summary.total_receivable);

        // Financial reports compile & compute cleanly
        let fin = store.load_financial_reports(today, today);
        assert!(fin.profit_and_loss.total_income > Decimal::ZERO);
        assert_eq!(
            fin.balance_sheet.total_assets,
            fin.balance_sheet.total_liabilities_and_equity + fin.balance_sheet.difference
        );
    }

    #[test]
    fn credit_note_updates_ledger_pnl_ageing_and_reverts_on_void() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        let mut store = MemoryStore::with_sample_data(today);

        let ageing_before = store.load_ageing_report(today);
        let bill = ageing_before
            .open_bills
            .iter()
            .find(|b| b.side == BillSide::Receivable)
            .unwrap()
            .clone();
        let fin_before = store.load_financial_reports(today, today);
        let ledger_before = store
            .fetch_party_summaries(false)
            .into_iter()
            .find(|s| s.party.id == bill.party_id)
            .unwrap();

        let amt = Decimal::from(1500);
        let cn = store
            .post_credit_note(NewCreditNoteRequest {
                note_date: today,
                note_type: counts_core::CreditNoteType::SaleReturn,
                party_id: bill.party_id,
                party_name: bill.party_name.clone(),
                original_trade_id: Some(bill.trade_id),
                original_bill_no: Some(bill.bill_no.clone()),
                amount: amt,
                reason: "Spoiled boxes returned".into(),
                notes: "Inspected at gate".into(),
                created_by: "accountant".into(),
                workstation: None,
            })
            .unwrap();
        assert_eq!(cn.note_prefix, "CN");
        assert_eq!(cn.display_number(), "CN-00001");

        // Ageing, Party Ledger, and P&L income all decrease by 1500
        let ageing_after = store.load_ageing_report(today);
        assert_eq!(
            ageing_after.summary.total_receivable,
            ageing_before.summary.total_receivable - amt
        );
        let ledger_after = store
            .fetch_party_summaries(false)
            .into_iter()
            .find(|s| s.party.id == bill.party_id)
            .unwrap();
        assert_eq!(ledger_after.closing_balance, ledger_before.closing_balance - amt);
        let fin_after = store.load_financial_reports(today, today);
        assert_eq!(
            fin_after.profit_and_loss.total_income,
            fin_before.profit_and_loss.total_income - amt
        );

        // Voiding reverts everything cleanly
        store.void_credit_note(cn.id, "Issued in error").unwrap();
        let ageing_void = store.load_ageing_report(today);
        assert_eq!(
            ageing_void.summary.total_receivable,
            ageing_before.summary.total_receivable
        );
        let ledger_void = store
            .fetch_party_summaries(false)
            .into_iter()
            .find(|s| s.party.id == bill.party_id)
            .unwrap();
        assert_eq!(ledger_void.closing_balance, ledger_before.closing_balance);
        let fin_void = store.load_financial_reports(today, today);
        assert_eq!(
            fin_void.profit_and_loss.total_income,
            fin_before.profit_and_loss.total_income
        );
    }

    #[test]
    fn dispatch_posts_freight_voucher_and_reverts_on_void() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        let mut store = MemoryStore::with_sample_data(today);

        let transporter = store
            .upsert_party(
                None,
                PartyFormRequest {
                    code: Some("SC".into()),
                    name: "Speed Cargo".into(),
                    party_type: PartyType::Transporter,
                    village_or_city: Some("Nashik".into()),
                    phone: Some("9800012345".into()),
                    gstin: None,
                    opening_balance: Decimal::ZERO,
                    opening_side: BalanceSide::Cr,
                    credit_limit: None,
                    notes: None,
                },
            )
            .unwrap();

        let fin_before = store.load_financial_reports(today, today);
        let d = store
            .post_dispatch(NewDispatchRequest {
                dispatch_date: today,
                vehicle_no: "mh15ab1234".into(),
                transporter_party_id: Some(transporter.id),
                transporter_name: Some(transporter.name.clone()),
                driver_name: "Raju".into(),
                driver_phone: "9999988888".into(),
                origin: "Nashik".into(),
                destination: "Pune".into(),
                linked_trade_id: None,
                linked_bill_no: None,
                pkgs_count: 80,
                weight_kg: Decimal::from(1600),
                freight_amount: Decimal::from(6000),
                hamali_amount: Decimal::from(400),
                advance_paid: Decimal::from(2000),
                payment_mode: PaymentMode::Cash,
                post_to_ledger: true,
                notes: "Evening load".into(),
                created_by: "admin".into(),
                workstation: None,
            })
            .unwrap();
        assert_eq!(d.display_number(), "LR-00001");
        assert_eq!(d.vehicle_no, "MH15AB1234");
        assert_eq!(d.balance_payable(), Decimal::from(4400));

        // Status transitions work
        store
            .update_dispatch_status(d.id, DispatchStatus::InTransit)
            .unwrap();
        assert_eq!(
            store.load_dispatches_range(today, today)[0].status,
            DispatchStatus::InTransit
        );

        // Expenses increased by 6400
        let fin_after = store.load_financial_reports(today, today);
        assert_eq!(
            fin_after.profit_and_loss.total_expenses,
            fin_before.profit_and_loss.total_expenses + Decimal::from(6400)
        );

        // Voiding reverts freight expense
        store.void_dispatch(d.id, "Cancelled trip").unwrap();
        let fin_void = store.load_financial_reports(today, today);
        assert_eq!(
            fin_void.profit_and_loss.total_expenses,
            fin_before.profit_and_loss.total_expenses
        );
    }

    #[test]
    fn daybook_closing_matches_next_day_opening_with_dispatch_advance() {
        let today = NaiveDate::from_ymd_opt(2026, 4, 20).unwrap();
        let tomorrow = today.succ_opt().unwrap();
        let mut store = MemoryStore::with_sample_data(today);

        let transporter = store
            .upsert_party(
                None,
                PartyFormRequest {
                    code: Some("DRT".into()),
                    name: "Daybook Roadlines".into(),
                    party_type: PartyType::Transporter,
                    village_or_city: None,
                    phone: None,
                    gstin: None,
                    opening_balance: Decimal::ZERO,
                    opening_side: BalanceSide::Cr,
                    credit_limit: None,
                    notes: None,
                },
            )
            .unwrap();

        let day_before = store.load_daybook(today);
        let d = store
            .post_dispatch(NewDispatchRequest {
                dispatch_date: today,
                vehicle_no: "MH15XY9999".into(),
                transporter_party_id: Some(transporter.id),
                transporter_name: Some(transporter.name.clone()),
                driver_name: "Driver".into(),
                driver_phone: "".into(),
                origin: "Nashik".into(),
                destination: "Mumbai".into(),
                linked_trade_id: None,
                linked_bill_no: None,
                pkgs_count: 10,
                weight_kg: Decimal::from(200),
                freight_amount: Decimal::from(5000),
                hamali_amount: Decimal::ZERO,
                advance_paid: Decimal::from(1500),
                payment_mode: PaymentMode::Cash,
                post_to_ledger: true,
                notes: "".into(),
                created_by: "admin".into(),
                workstation: None,
            })
            .unwrap();

        let day1 = store.load_daybook(today);
        let day2 = store.load_daybook(tomorrow);
        assert_eq!(day1.summary.closing_balance, day2.summary.opening_balance);
        assert_eq!(
            day1.summary.cash_net,
            day_before.summary.cash_net - Decimal::from(1500)
        );

        // Transporter freight must appear in Expense Breakdown by_party via voucher_party_id
        let fin = store.load_financial_reports(today, today);
        assert!(
            fin.expense_breakdown
                .by_party
                .iter()
                .any(|p| p.category == "Daybook Roadlines" && p.amount == Decimal::from(5000))
        );

        // Voiding dispatch voucher directly must be blocked
        let vid = d.voucher_id.unwrap();
        assert!(store.void_voucher(vid, "bypass attempt").is_err());
    }

    #[test]
    fn void_guards_block_owned_vouchers_and_trades_with_credit_notes() {
        let today = NaiveDate::from_ymd_opt(2026, 4, 21).unwrap();
        let mut store = MemoryStore::with_sample_data(today);
        let buyer = store
            .upsert_party(
                None,
                PartyFormRequest {
                    code: Some("BCN".into()),
                    name: "Buyer Guard Test".into(),
                    party_type: PartyType::Buyer,
                    village_or_city: None,
                    phone: None,
                    gstin: None,
                    opening_balance: Decimal::ZERO,
                    opening_side: BalanceSide::Dr,
                    credit_limit: None,
                    notes: None,
                },
            )
            .unwrap();

        let trade = store
            .post_trade(NewTradeRequest {
                trade_date: today,
                trade_mode: TradeMode::DirectSale,
                seller_party_id: None,
                seller_name: None,
                buyer_party_id: Some(buyer.id),
                buyer_name: Some(buyer.name.clone()),
                lines: vec![TradeLine::compute(
                    "Apple".into(),
                    None,
                    10,
                    Decimal::from(100),
                    Decimal::ZERO,
                    Decimal::from(100),
                    Decimal::from(100),
                )],
                charges: vec![],
                notes: None,
                created_by: "admin".into(),
                workstation: None,
            })
            .unwrap();

        // Direct void_voucher on a trade voucher is rejected
        assert!(
            store
                .void_voucher(trade.voucher_id.unwrap(), "wrong screen")
                .is_err()
        );

        let cn = store
            .post_credit_note(NewCreditNoteRequest {
                note_date: today,
                note_type: counts_core::CreditNoteType::SaleReturn,
                party_id: buyer.id,
                party_name: buyer.name.clone(),
                original_trade_id: Some(trade.id),
                original_bill_no: Some(trade.display_number()),
                amount: Decimal::from(500),
                reason: "Spoiled".into(),
                notes: "".into(),
                created_by: "admin".into(),
                workstation: None,
            })
            .unwrap();

        // Direct void_voucher on a credit note voucher is rejected
        assert!(
            store
                .void_voucher(cn.voucher_id.unwrap(), "wrong screen")
                .is_err()
        );
        // Voiding a trade with a posted credit note is rejected
        assert!(store.void_trade(trade.id, "cannot void").is_err());

        // After voiding the credit note, voiding the trade succeeds
        store.void_credit_note(cn.id, "reversed").unwrap();
        assert!(store.void_trade(trade.id, "now safe").is_ok());
    }
}
