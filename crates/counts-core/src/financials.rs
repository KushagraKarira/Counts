use crate::domain::{Account, AccountSubtype, AccountType, BalanceSide, Party, PartyType};
use chrono::NaiveDate;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use uuid::Uuid;

/// Raw posted voucher line joined with its voucher date for financial statement aggregation.
#[derive(Debug, Clone)]
pub struct PostedEntryLine {
    pub voucher_date: NaiveDate,
    pub account_id: Uuid,
    pub party_id: Option<Uuid>,
    pub voucher_party_id: Option<Uuid>,
    pub debit: Decimal,
    pub credit: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccountBalanceRow {
    pub account_id: Uuid,
    pub code: String,
    pub name: String,
    pub account_type: AccountType,
    pub subtype: AccountSubtype,
    pub opening_dr: Decimal,
    pub opening_cr: Decimal,
    pub period_dr: Decimal,
    pub period_cr: Decimal,
    pub closing_dr: Decimal,
    pub closing_cr: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrialBalanceReport {
    pub from_date: NaiveDate,
    pub to_date: NaiveDate,
    pub rows: Vec<AccountBalanceRow>,
    pub total_opening_dr: Decimal,
    pub total_opening_cr: Decimal,
    pub total_period_dr: Decimal,
    pub total_period_cr: Decimal,
    pub total_closing_dr: Decimal,
    pub total_closing_cr: Decimal,
    pub is_balanced: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StatementLine {
    pub code: String,
    pub name: String,
    pub subtype: AccountSubtype,
    pub amount: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProfitAndLossReport {
    pub from_date: NaiveDate,
    pub to_date: NaiveDate,
    pub income_lines: Vec<StatementLine>,
    pub total_income: Decimal,
    pub direct_purchase_lines: Vec<StatementLine>,
    pub total_direct_purchases: Decimal,
    pub operating_expense_lines: Vec<StatementLine>,
    pub total_operating_expenses: Decimal,
    pub total_expenses: Decimal,
    pub gross_profit: Decimal,
    /// `total_income - total_expenses` (negative indicates Net Loss).
    pub net_profit: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BalanceSheetReport {
    pub as_of_date: NaiveDate,
    pub assets: Vec<StatementLine>,
    pub total_assets: Decimal,
    pub liabilities: Vec<StatementLine>,
    pub total_liabilities: Decimal,
    pub equity: Vec<StatementLine>,
    pub total_equity: Decimal,
    /// Cumulative net profit (Income - Expense) up to `as_of_date`.
    pub retained_earnings: Decimal,
    pub total_liabilities_and_equity: Decimal,
    /// `total_assets - total_liabilities_and_equity` (0.00 when opening balances & entries balance).
    pub difference: Decimal,
    /// Sum of individual party opening Dr/Cr vs Receivable/Payable control account openings.
    pub party_opening_diff: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExpenseBreakdownRow {
    pub category: String,
    pub source: String,
    pub entry_count: usize,
    pub amount: Decimal,
    pub share_pct: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExpenseBreakdownReport {
    pub from_date: NaiveDate,
    pub to_date: NaiveDate,
    pub total_account_expenses: Decimal,
    pub total_party_expenses: Decimal,
    pub by_account: Vec<ExpenseBreakdownRow>,
    pub by_party: Vec<ExpenseBreakdownRow>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FinancialReportsBundle {
    pub from_date: NaiveDate,
    pub to_date: NaiveDate,
    pub trial_balance: TrialBalanceReport,
    pub profit_and_loss: ProfitAndLossReport,
    pub balance_sheet: BalanceSheetReport,
    pub expense_breakdown: ExpenseBreakdownReport,
}

fn split_dr_cr(signed_dr: Decimal) -> (Decimal, Decimal) {
    let v = signed_dr.round_dp(2);
    if v >= Decimal::ZERO {
        (v, Decimal::ZERO)
    } else {
        (Decimal::ZERO, -v)
    }
}

fn account_opening_signed_dr(acc: &Account) -> Decimal {
    match acc.opening_side {
        BalanceSide::Dr => acc.opening_balance.abs().round_dp(2),
        BalanceSide::Cr => -acc.opening_balance.abs().round_dp(2),
    }
}

/// Builds Trial Balance, Profit & Loss, Balance Sheet, and Expense Breakdown from chart of accounts
/// and posted double-entry lines (`voucher_date <= to_date`).
pub fn build_financial_reports(
    from_date: NaiveDate,
    to_date: NaiveDate,
    accounts: &[Account],
    parties: &[Party],
    entries: &[PostedEntryLine],
) -> FinancialReportsBundle {
    let acc_map: HashMap<Uuid, &Account> = accounts.iter().map(|a| (a.id, a)).collect();
    let party_map: HashMap<Uuid, &Party> = parties.iter().map(|p| (p.id, p)).collect();

    let mut opening_signed: HashMap<Uuid, Decimal> = HashMap::new();
    let mut period_dr: HashMap<Uuid, Decimal> = HashMap::new();
    let mut period_cr: HashMap<Uuid, Decimal> = HashMap::new();
    let mut closing_signed: HashMap<Uuid, Decimal> = HashMap::new();

    for acc in accounts {
        let op = account_opening_signed_dr(acc);
        opening_signed.insert(acc.id, op);
        closing_signed.insert(acc.id, op);
    }

    // Reconcile individual party openings (net Dr - Cr) against control accounts 1100/2100 openings.
    let control_opening_net: Decimal = accounts
        .iter()
        .filter(|a| matches!(a.subtype, AccountSubtype::Receivable | AccountSubtype::Payable))
        .map(account_opening_signed_dr)
        .sum();
    let party_opening_net: Decimal = parties
        .iter()
        .map(|p| match p.opening_side {
            BalanceSide::Dr => p.opening_balance.abs().round_dp(2),
            BalanceSide::Cr => -p.opening_balance.abs().round_dp(2),
        })
        .sum();
    let party_opening_diff = (party_opening_net - control_opening_net).round_dp(2);

    // Expense party breakdown (Expenses & Transporter party categories, attributing header party on dispatch/freight expenses).
    let mut party_exp_map: BTreeMap<Uuid, (String, String, usize, Decimal)> = BTreeMap::new();
    let mut acc_exp_count: HashMap<Uuid, usize> = HashMap::new();

    for e in entries {
        if e.voucher_date > to_date {
            continue;
        }
        let delta = e.debit - e.credit;
        *closing_signed.entry(e.account_id).or_insert(Decimal::ZERO) += delta;

        if e.voucher_date < from_date {
            *opening_signed.entry(e.account_id).or_insert(Decimal::ZERO) += delta;
        } else {
            *period_dr.entry(e.account_id).or_insert(Decimal::ZERO) += e.debit;
            *period_cr.entry(e.account_id).or_insert(Decimal::ZERO) += e.credit;

            let is_operating_expense = acc_map.get(&e.account_id).is_some_and(|acc| {
                acc.account_type == AccountType::Expense
                    && acc.subtype != AccountSubtype::TradingPurchase
            });
            if is_operating_expense && delta != Decimal::ZERO {
                *acc_exp_count.entry(e.account_id).or_insert(0) += 1;
            }

            if is_operating_expense
                && delta > Decimal::ZERO
                && let Some(pid) = e.party_id.or(e.voucher_party_id)
                && let Some(party) = party_map.get(&pid)
                && matches!(party.party_type, PartyType::Expenses | PartyType::Transporter)
            {
                let item = party_exp_map.entry(pid).or_insert_with(|| {
                    (
                        party.name.clone(),
                        party.party_type.label().to_string(),
                        0,
                        Decimal::ZERO,
                    )
                });
                item.2 += 1;
                item.3 += delta;
            }
        }
    }

    // Sort accounts by code for standard accounting report order
    let mut sorted_accounts: Vec<&Account> = accounts.iter().collect();
    sorted_accounts.sort_by_key(|a| a.code.clone());

    // 1. Trial Balance
    let mut tb_rows = Vec::new();
    let mut tot_op_dr = Decimal::ZERO;
    let mut tot_op_cr = Decimal::ZERO;
    let mut tot_pd_dr = Decimal::ZERO;
    let mut tot_pd_cr = Decimal::ZERO;
    let mut tot_cl_dr = Decimal::ZERO;
    let mut tot_cl_cr = Decimal::ZERO;

    // 2. Profit & Loss (period [from_date, to_date])
    let mut income_lines = Vec::new();
    let mut total_income = Decimal::ZERO;
    let mut direct_purchase_lines = Vec::new();
    let mut total_direct_purchases = Decimal::ZERO;
    let mut operating_expense_lines = Vec::new();
    let mut total_operating_expenses = Decimal::ZERO;

    // 3. Balance Sheet (as of to_date)
    let mut assets = Vec::new();
    let mut total_assets = Decimal::ZERO;
    let mut liabilities = Vec::new();
    let mut total_liabilities = Decimal::ZERO;
    let mut equity = Vec::new();
    let mut total_equity = Decimal::ZERO;
    let mut cum_income = Decimal::ZERO;
    let mut cum_expense = Decimal::ZERO;

    // 4. Expense Breakdown by account (operating + trading purchases tracked separately)
    let mut raw_acc_expenses: Vec<(String, String, usize, Decimal)> = Vec::new();

    for acc in sorted_accounts {
        let op = opening_signed.get(&acc.id).copied().unwrap_or(Decimal::ZERO);
        let p_dr = period_dr.get(&acc.id).copied().unwrap_or(Decimal::ZERO).round_dp(2);
        let p_cr = period_cr.get(&acc.id).copied().unwrap_or(Decimal::ZERO).round_dp(2);
        let cl = closing_signed.get(&acc.id).copied().unwrap_or(Decimal::ZERO).round_dp(2);

        let (op_dr, op_cr) = split_dr_cr(op);
        let (cl_dr, cl_cr) = split_dr_cr(cl);

        if op_dr > Decimal::ZERO
            || op_cr > Decimal::ZERO
            || p_dr > Decimal::ZERO
            || p_cr > Decimal::ZERO
            || cl_dr > Decimal::ZERO
            || cl_cr > Decimal::ZERO
        {
            tot_op_dr += op_dr;
            tot_op_cr += op_cr;
            tot_pd_dr += p_dr;
            tot_pd_cr += p_cr;
            tot_cl_dr += cl_dr;
            tot_cl_cr += cl_cr;
            tb_rows.push(AccountBalanceRow {
                account_id: acc.id,
                code: acc.code.clone(),
                name: acc.name.clone(),
                account_type: acc.account_type,
                subtype: acc.subtype,
                opening_dr: op_dr,
                opening_cr: op_cr,
                period_dr: p_dr,
                period_cr: p_cr,
                closing_dr: cl_dr,
                closing_cr: cl_cr,
            });
        }

        match acc.account_type {
            AccountType::Income => {
                // Normal balance for Income is Credit (cr - dr)
                let period_amt = (p_cr - p_dr).round_dp(2);
                if period_amt != Decimal::ZERO {
                    total_income += period_amt;
                    income_lines.push(StatementLine {
                        code: acc.code.clone(),
                        name: acc.name.clone(),
                        subtype: acc.subtype,
                        amount: period_amt,
                    });
                }
                cum_income += -cl;
            }
            AccountType::Expense => {
                // Normal balance for Expense is Debit (dr - cr)
                let period_amt = (p_dr - p_cr).round_dp(2);
                if period_amt != Decimal::ZERO {
                    if acc.subtype == AccountSubtype::TradingPurchase {
                        total_direct_purchases += period_amt;
                        direct_purchase_lines.push(StatementLine {
                            code: acc.code.clone(),
                            name: acc.name.clone(),
                            subtype: acc.subtype,
                            amount: period_amt,
                        });
                    } else {
                        total_operating_expenses += period_amt;
                        operating_expense_lines.push(StatementLine {
                            code: acc.code.clone(),
                            name: acc.name.clone(),
                            subtype: acc.subtype,
                            amount: period_amt,
                        });
                        if period_amt > Decimal::ZERO {
                            let cnt = acc_exp_count.get(&acc.id).copied().unwrap_or(1);
                            raw_acc_expenses.push((
                                acc.name.clone(),
                                "Expense Account".into(),
                                cnt,
                                period_amt,
                            ));
                        }
                    }
                }
                cum_expense += cl;
            }
            AccountType::Asset => {
                if cl != Decimal::ZERO {
                    total_assets += cl;
                    assets.push(StatementLine {
                        code: acc.code.clone(),
                        name: acc.name.clone(),
                        subtype: acc.subtype,
                        amount: cl,
                    });
                }
            }
            AccountType::Liability => {
                let liab = -cl;
                if liab != Decimal::ZERO {
                    total_liabilities += liab;
                    liabilities.push(StatementLine {
                        code: acc.code.clone(),
                        name: acc.name.clone(),
                        subtype: acc.subtype,
                        amount: liab,
                    });
                }
            }
            AccountType::Equity => {
                let eq = -cl;
                if eq != Decimal::ZERO {
                    total_equity += eq;
                    equity.push(StatementLine {
                        code: acc.code.clone(),
                        name: acc.name.clone(),
                        subtype: acc.subtype,
                        amount: eq,
                    });
                }
            }
        }
    }

    let total_expenses = (total_direct_purchases + total_operating_expenses).round_dp(2);
    let gross_profit = (total_income - total_direct_purchases).round_dp(2);
    let net_profit = (total_income - total_expenses).round_dp(2);

    let retained_earnings = (cum_income - cum_expense).round_dp(2);
    let total_liabilities_and_equity = (total_liabilities + total_equity + retained_earnings).round_dp(2);
    let difference = (total_assets - total_liabilities_and_equity).round_dp(2);

    let total_account_expenses: Decimal = raw_acc_expenses.iter().map(|r| r.3).sum();
    let mut by_account: Vec<ExpenseBreakdownRow> = raw_acc_expenses
        .into_iter()
        .map(|(category, source, entry_count, amount)| ExpenseBreakdownRow {
            category,
            source,
            entry_count,
            amount,
            share_pct: if total_account_expenses > Decimal::ZERO {
                (amount * Decimal::from(100) / total_account_expenses).round_dp(1)
            } else {
                Decimal::ZERO
            },
        })
        .collect();
    by_account.sort_by_key(|a| std::cmp::Reverse(a.amount));

    let total_party_expenses: Decimal = party_exp_map.values().map(|r| r.3).sum();
    let mut by_party: Vec<ExpenseBreakdownRow> = party_exp_map
        .into_values()
        .map(|(category, source, entry_count, amount)| ExpenseBreakdownRow {
            category,
            source,
            entry_count,
            amount: amount.round_dp(2),
            share_pct: if total_party_expenses > Decimal::ZERO {
                (amount * Decimal::from(100) / total_party_expenses).round_dp(1)
            } else {
                Decimal::ZERO
            },
        })
        .collect();
    by_party.sort_by_key(|a| std::cmp::Reverse(a.amount));

    FinancialReportsBundle {
        from_date,
        to_date,
        trial_balance: TrialBalanceReport {
            from_date,
            to_date,
            rows: tb_rows,
            total_opening_dr: tot_op_dr.round_dp(2),
            total_opening_cr: tot_op_cr.round_dp(2),
            total_period_dr: tot_pd_dr.round_dp(2),
            total_period_cr: tot_pd_cr.round_dp(2),
            total_closing_dr: tot_cl_dr.round_dp(2),
            total_closing_cr: tot_cl_cr.round_dp(2),
            is_balanced: tot_cl_dr.round_dp(2) == tot_cl_cr.round_dp(2),
        },
        profit_and_loss: ProfitAndLossReport {
            from_date,
            to_date,
            income_lines,
            total_income: total_income.round_dp(2),
            direct_purchase_lines,
            total_direct_purchases: total_direct_purchases.round_dp(2),
            operating_expense_lines,
            total_operating_expenses: total_operating_expenses.round_dp(2),
            total_expenses,
            gross_profit,
            net_profit,
        },
        balance_sheet: BalanceSheetReport {
            as_of_date: to_date,
            assets,
            total_assets: total_assets.round_dp(2),
            liabilities,
            total_liabilities: total_liabilities.round_dp(2),
            equity,
            total_equity: total_equity.round_dp(2),
            retained_earnings,
            total_liabilities_and_equity,
            difference,
            party_opening_diff,
        },
        expense_breakdown: ExpenseBreakdownReport {
            from_date,
            to_date,
            total_account_expenses: total_account_expenses.round_dp(2),
            total_party_expenses: total_party_expenses.round_dp(2),
            by_account,
            by_party,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_acc(code: &str, name: &str, ty: AccountType, sub: AccountSubtype) -> Account {
        Account {
            id: Uuid::new_v4(),
            firm_id: Uuid::new_v4(),
            code: code.into(),
            name: name.into(),
            account_type: ty,
            subtype: sub,
            party_id: None,
            opening_balance: Decimal::ZERO,
            opening_side: BalanceSide::Dr,
            is_system: true,
            is_active: true,
        }
    }

    #[test]
    fn builds_balanced_trial_balance_pnl_balance_sheet_and_expenses() {
        let cash = mk_acc("1001", "Cash in Hand", AccountType::Asset, AccountSubtype::Cash);
        let ar = mk_acc("1100", "Buyer Receivables", AccountType::Asset, AccountSubtype::Receivable);
        let ap = mk_acc("2100", "Supplier Payables", AccountType::Liability, AccountSubtype::Payable);
        let sales = mk_acc("4002", "Direct Sales", AccountType::Income, AccountSubtype::TradingSales);
        let pur = mk_acc("5001", "Direct Purchases", AccountType::Expense, AccountSubtype::TradingPurchase);
        let fee = mk_acc("5002", "Mandi Fee", AccountType::Expense, AccountSubtype::MandiFee);

        let transport_party = Party {
            id: Uuid::new_v4(),
            firm_id: cash.firm_id,
            code: None,
            name: "Fast Logistics".into(),
            party_type: PartyType::Transporter,
            village_or_city: None,
            phone: None,
            gstin: None,
            opening_balance: Decimal::ZERO,
            opening_side: BalanceSide::Cr,
            credit_limit: None,
            notes: None,
            is_active: true,
            created_at: chrono::Utc::now(),
        };

        let d1 = NaiveDate::from_ymd_opt(2027, 1, 1).unwrap();
        let d2 = NaiveDate::from_ymd_opt(2027, 1, 5).unwrap();
        let entries = vec![
            // Direct Purchase 10,000 on credit
            PostedEntryLine { voucher_date: d1, account_id: pur.id, party_id: None, voucher_party_id: None, debit: Decimal::from(10000), credit: Decimal::ZERO },
            PostedEntryLine { voucher_date: d1, account_id: ap.id, party_id: None, voucher_party_id: None, debit: Decimal::ZERO, credit: Decimal::from(10000) },
            // Direct Sale 15,000 on credit
            PostedEntryLine { voucher_date: d2, account_id: ar.id, party_id: None, voucher_party_id: None, debit: Decimal::from(15000), credit: Decimal::ZERO },
            PostedEntryLine { voucher_date: d2, account_id: sales.id, party_id: None, voucher_party_id: None, debit: Decimal::ZERO, credit: Decimal::from(15000) },
            // Mandi Fee paid 1,200 cash linked to transporter via voucher header party_id (matches dispatch/LR pattern)
            PostedEntryLine { voucher_date: d2, account_id: fee.id, party_id: None, voucher_party_id: Some(transport_party.id), debit: Decimal::from(1200), credit: Decimal::ZERO },
            PostedEntryLine { voucher_date: d2, account_id: cash.id, party_id: None, voucher_party_id: Some(transport_party.id), debit: Decimal::ZERO, credit: Decimal::from(1200) },
        ];

        let bundle = build_financial_reports(
            d1,
            d2,
            &[cash, ar, ap, sales, pur, fee],
            &[transport_party],
            &entries,
        );

        assert!(bundle.trial_balance.is_balanced);
        assert_eq!(bundle.trial_balance.total_closing_dr, Decimal::from(26200));
        assert_eq!(bundle.trial_balance.total_closing_cr, Decimal::from(26200));

        assert_eq!(bundle.profit_and_loss.total_income, Decimal::from(15000));
        assert_eq!(bundle.profit_and_loss.gross_profit, Decimal::from(5000));
        assert_eq!(bundle.profit_and_loss.net_profit, Decimal::from(3800));

        // Assets = 15,000 AR - 1,200 Cash = 13,800; Liab = 10,000 AP; Retained Earnings = 3,800
        assert_eq!(bundle.balance_sheet.total_assets, Decimal::from(13800));
        assert_eq!(bundle.balance_sheet.total_liabilities, Decimal::from(10000));
        assert_eq!(bundle.balance_sheet.retained_earnings, Decimal::from(3800));
        assert_eq!(bundle.balance_sheet.difference, Decimal::ZERO);

        assert_eq!(bundle.expense_breakdown.total_account_expenses, Decimal::from(1200));
        assert_eq!(bundle.expense_breakdown.by_party.len(), 1);
        assert_eq!(bundle.expense_breakdown.by_party[0].category, "Fast Logistics");
        assert_eq!(bundle.expense_breakdown.by_party[0].share_pct, Decimal::from(100));
        assert_eq!(bundle.balance_sheet.party_opening_diff, Decimal::ZERO);
    }

    #[test]
    fn party_opening_diff_detects_unlinked_party_openings() {
        let d = NaiveDate::from_ymd_opt(2026, 4, 1).unwrap();
        let accounts = vec![
            mk_acc("1200", "Buyer Receivables", AccountType::Asset, AccountSubtype::Receivable),
            mk_acc("2100", "Supplier Payables", AccountType::Liability, AccountSubtype::Payable),
        ];
        let parties = vec![Party {
            id: Uuid::new_v4(),
            firm_id: accounts[0].firm_id,
            code: Some("P1".into()),
            name: "Opening Test".into(),
            party_type: PartyType::Buyer,
            village_or_city: None,
            phone: None,
            gstin: None,
            opening_balance: Decimal::from(2500),
            opening_side: BalanceSide::Dr,
            credit_limit: None,
            notes: None,
            is_active: true,
            created_at: chrono::Utc::now(),
        }];
        let bundle = build_financial_reports(d, d, &accounts, &parties, &[]);
        assert_eq!(bundle.balance_sheet.party_opening_diff, Decimal::from(2500));
    }
}
