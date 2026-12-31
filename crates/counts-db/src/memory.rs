use crate::postgres::summarize_daybook;
use crate::{DaybookSnapshot, DbError, NewPartyRequest};
use chrono::{NaiveDate, Utc};
use counts_core::{
    Account, AccountSubtype, AccountType, BalanceSide, Firm, NewVoucherRequest, Party, PartyType,
    PaymentMode, Voucher, VoucherStatus, VoucherType, build_balanced_entries,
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
    seq: HashMap<String, i64>,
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
        let mk_party = |name: &str, pt: PartyType, loc: &str, phone: &str| Party {
            id: Uuid::new_v4(),
            firm_id,
            code: None,
            name: name.into(),
            party_type: pt,
            village_or_city: Some(loc.into()),
            phone: Some(phone.into()),
            gstin: None,
            opening_balance: Decimal::ZERO,
            opening_side: BalanceSide::Dr,
            credit_limit: None,
            notes: None,
            is_active: true,
            created_at: now,
        };

        let p_farmer = mk_party("Ramesh Patil", PartyType::Farmer, "Pimpalgaon", "98220 11101");
        let p_buyer = mk_party("Kisan Fresh Mart", PartyType::Buyer, "Pune", "98220 22202");
        let p_trader = mk_party("Mahesh Agro Traders", PartyType::Trader, "Lasalgaon", "98220 33303");
        let p_hamal = mk_party("Suresh Loader Team", PartyType::Staff, "Yard Gate 2", "98220 44404");

        let mut store = Self {
            firm,
            accounts: vec![cash.clone(), bank.clone(), upi.clone(), recv.clone(), adv.clone(), pay.clone(), arhat, sales, pur, hamali],
            parties: vec![p_farmer.clone(), p_buyer.clone(), p_trader.clone(), p_hamal.clone()],
            vouchers: Vec::new(),
            seq: HashMap::new(),
        };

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
            .filter(|v| v.voucher_date == date)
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

    pub fn create_party(&mut self, req: NewPartyRequest) -> Party {
        let party = Party {
            id: Uuid::new_v4(),
            firm_id: self.firm.id,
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
            created_at: Utc::now(),
        };
        self.parties.push(party.clone());
        self.parties
            .sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        party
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
        assert_eq!(snap.summary.posted_count, 4);
    }
}
