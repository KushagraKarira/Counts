use crate::postgres::summarize_daybook;
use crate::{CrateSnapshot, CrateTypeFormRequest, DaybookSnapshot, DbError, NewPartyRequest, PartyFormRequest};
use chrono::{NaiveDate, Utc};
use counts_core::{
    Account, AccountSubtype, AccountType, BalanceSide, ChargeSide, CrateMovement,
    CrateMovementStatus, CrateMovementType, CrateType, Firm, NewCrateMovementRequest,
    NewTradeRequest, NewVoucherRequest, Party, PartyBalanceSummary, PartyStatement, PartyType,
    PaymentMode, RawPartyEntry, Trade, TradeAccounts, TradeCharge, TradeLine, TradeMode,
    TradeStatus, Voucher, VoucherStatus, VoucherType, build_balanced_entries,
    build_party_statement, build_trade_voucher, compute_party_crate_balances, signed_amount,
    summarize_crates,
};
use rust_decimal::Decimal;
use std::collections::HashMap;
use uuid::Uuid;

/// In-memory store strictly for **Preview Mode** (when no PostgreSQL server is connected yet)
/// and deterministic unit tests. Changes here are NOT persisted.
pub struct MemoryStore {
    firm: Firm,
    accounts: Vec<Account>,
    parties: Vec<Party>,
    vouchers: Vec<Voucher>,
    trades: Vec<Trade>,
    crate_types: Vec<CrateType>,
    crate_movements: Vec<CrateMovement>,
    seq: HashMap<String, i64>,
    bill_seq: HashMap<String, i64>,
    crate_seq: i64,
}

impl MemoryStore {
    pub fn with_sample_data(today: NaiveDate) -> Self {
        let firm_id = Uuid::new_v4();
        let firm = Firm {
            id: firm_id,
            name: "JJ Fruits".to_string(),
            legal_name: Some("JJ Fruits Wholesale".to_string()),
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

        let cash = mk_acc("1001", "Cash in Hand (Galla)", AccountType::Asset, AccountSubtype::Cash, 85000);
        let bank = mk_acc("1002", "Primary Bank A/c", AccountType::Asset, AccountSubtype::Bank, 145000);
        let upi = mk_acc("1003", "UPI / QR Settlement", AccountType::Asset, AccountSubtype::Upi, 0);
        let recv = mk_acc("1100", "Buyer Receivables (Kharedar)", AccountType::Asset, AccountSubtype::Receivable, 0);
        let adv = mk_acc("1200", "Farmer / Staff Advances (Udhaar)", AccountType::Asset, AccountSubtype::AdvanceUdhaar, 0);
        let pay = mk_acc("2100", "Farmer / Supplier Payables (Kisan)", AccountType::Liability, AccountSubtype::Payable, 0);
        let arhat = mk_acc("4001", "Commission Income (Arhat)", AccountType::Income, AccountSubtype::CommissionIncome, 0);
        let sales = mk_acc("4002", "Direct Trading Sales", AccountType::Income, AccountSubtype::TradingSales, 0);
        let pur = mk_acc("5001", "Direct Trading Purchases", AccountType::Expense, AccountSubtype::TradingPurchase, 0);
        let hamali = mk_acc("5003", "Hamali / Loading Charges", AccountType::Expense, AccountSubtype::HamaliExpense, 0);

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
            "Kisan Fresh Mart",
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
        let ct_gunny = mk_ct("GUNNY", "Gunny Bag (Bardana)", 50);

        let mut store = Self {
            firm,
            accounts: vec![cash.clone(), bank.clone(), upi.clone(), recv.clone(), adv.clone(), pay.clone(), arhat, sales, pur, hamali],
            parties: vec![p_farmer.clone(), p_buyer.clone(), p_trader.clone(), p_hamal.clone()],
            vouchers: Vec::new(),
            trades: Vec::new(),
            crate_types: vec![ct_pl20.clone(), ct_mango.clone(), ct_grape, ct_apple.clone(), ct_gunny],
            crate_movements: Vec::new(),
            seq: HashMap::new(),
            bill_seq: HashMap::new(),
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
                narration: "Kisan patti payout after arhat & hamali".into(),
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
                        label: "Arhat (6%)".into(),
                        side: ChargeSide::DeductFromSeller,
                        amount: Decimal::from(2265),
                    },
                    TradeCharge {
                        label: "Hamali".into(),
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

        let summary = summarize_daybook(base_opening + prior_net, &day_vouchers);
        DaybookSnapshot {
            date,
            firm: self.firm.clone(),
            accounts: self.accounts.clone(),
            parties: self.parties.clone(),
            vouchers: day_vouchers,
            summary,
        }
    }

    pub fn post_voucher(&mut self, req: NewVoucherRequest) -> Result<Voucher, DbError> {
        let id = Uuid::new_v4();
        let entries = build_balanced_entries(id, &req)?;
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
            status: VoucherStatus::Posted,
            void_reason: None,
            created_by: req.created_by,
            workstation: req.workstation,
            created_at: Utc::now(),
            entries,
        };
        self.vouchers.push(voucher.clone());
        Ok(voucher)
    }

    pub fn void_voucher(&mut self, voucher_id: Uuid, reason: &str) -> Result<(), DbError> {
        let v = self
            .vouchers
            .iter_mut()
            .find(|v| v.id == voucher_id && v.status == VoucherStatus::Posted)
            .ok_or_else(|| DbError::NotFound("Posted voucher not found".into()))?;
        v.status = VoucherStatus::Voided;
        v.void_reason = Some(reason.trim().to_string());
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
                    raw_entries.push(RawPartyEntry {
                        voucher_id: v.id,
                        date: v.voucher_date,
                        voucher_no: v.display_number(),
                        voucher_type: v.voucher_type,
                        payment_mode: v.payment_mode,
                        reference_no: v.reference_no.clone(),
                        narration: v.narration.clone(),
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

        let party = match party_id {
            None => {
                let p = Party {
                    id: Uuid::new_v4(),
                    firm_id: self.firm.id,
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
        self.parties
            .sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        Ok(party)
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

    pub fn load_trades(&self, date: NaiveDate) -> Vec<Trade> {
        let mut list: Vec<Trade> = self
            .trades
            .iter()
            .filter(|t| t.trade_date == date)
            .cloned()
            .collect();
        list.reverse();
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
        Ok(trade)
    }

    pub fn void_trade(&mut self, trade_id: Uuid, reason: &str) -> Result<(), DbError> {
        let t = self
            .trades
            .iter_mut()
            .find(|t| t.id == trade_id && t.status == TradeStatus::Posted)
            .ok_or_else(|| DbError::NotFound("Posted trade not found".into()))?;
        t.status = TradeStatus::Voided;
        if let Some(vid) = t.voucher_id
            && let Some(v) = self.vouchers.iter_mut().find(|v| v.id == vid)
        {
            v.status = VoucherStatus::Voided;
            v.void_reason = Some(reason.trim().to_string());
        }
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
        self.crate_types
            .sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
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
        Ok(cm)
    }

    pub fn void_crate_movement(&mut self, movement_id: Uuid, reason: &str) -> Result<(), DbError> {
        let m = self
            .crate_movements
            .iter_mut()
            .find(|m| m.id == movement_id && m.status == CrateMovementStatus::Posted)
            .ok_or_else(|| DbError::NotFound("Posted crate movement not found".into()))?;
        m.status = CrateMovementStatus::Voided;
        m.void_reason = Some(reason.trim().to_string());
        Ok(())
    }

    pub fn update_firm(&mut self, firm: Firm) {
        self.firm = firm;
    }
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
    fn party_khata_summaries_and_statement() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        let store = MemoryStore::with_sample_data(today);
        let summaries = store.fetch_party_summaries(false);
        assert_eq!(summaries.len(), 4);

        // Kisan Fresh Mart: opening Dr 95,000 - receipt Cr 42,500 + patti Dr (28000+9750+378=38128) = Dr 90,628
        let buyer = summaries
            .iter()
            .find(|s| s.party.name == "Kisan Fresh Mart")
            .unwrap();
        assert_eq!(buyer.closing_balance, Decimal::from(90628));
        assert_eq!(buyer.closing_side, BalanceSide::Dr);
        assert!(buyer.over_credit_limit);

        let stmt = store
            .load_party_statement(buyer.party.id, today, today)
            .unwrap();
        assert_eq!(stmt.opening_balance, Decimal::from(95000));
        assert_eq!(stmt.closing_balance, Decimal::from(90628));
        assert_eq!(stmt.rows.len(), 2); // 1 cash receipt + 1 patti journal
    }

    #[test]
    fn voiding_trade_voids_linked_journal_and_reverts_khata() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        let mut store = MemoryStore::with_sample_data(today);
        let trades = store.load_trades(today);
        assert_eq!(trades.len(), 2);

        let patti = trades
            .iter()
            .find(|t| t.trade_mode == TradeMode::CommissionAgency)
            .unwrap();
        store.void_trade(patti.id, "Auction cancelled").unwrap();

        let buyer = store
            .fetch_party_summaries(false)
            .into_iter()
            .find(|s| s.party.name == "Kisan Fresh Mart")
            .unwrap();
        // Back to opening Dr 95,000 - receipt Cr 42,500 = Dr 52,500
        assert_eq!(buyer.closing_balance, Decimal::from(52500));
    }

    #[test]
    fn sample_crates_track_pending_and_void() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        let mut store = MemoryStore::with_sample_data(today);
        let snap = store.load_crate_snapshot(today);
        // Kisan Fresh Mart: 35 issued - 15 returned = 20 PL20 (@ 150 = 3000)
        // Mahesh Agro Traders: 12 APCRT (@ 60 = 720)
        assert_eq!(snap.summary.total_pending, 32);
        assert_eq!(snap.summary.total_deposit_value, Decimal::from(3720));
        assert_eq!(snap.summary.parties_holding, 2);

        let target = snap.movements[0].id;
        store.void_crate_movement(target, "Wrong entry").unwrap();
        let after = store.load_crate_snapshot(today);
        assert_eq!(after.summary.total_pending, 20);
    }
}
