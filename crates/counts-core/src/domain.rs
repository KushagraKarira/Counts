use chrono::{DateTime, Datelike, NaiveDate, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BalanceSide {
    Dr,
    Cr,
}

impl BalanceSide {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Dr => "dr",
            Self::Cr => "cr",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "cr" => Self::Cr,
            _ => Self::Dr,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PartyType {
    Customer,
    Supplier,
    Transporter,
    Expenses,
    Farmer,
    Buyer,
    Trader,
    Staff,
    Bank,
    Other,
}

impl PartyType {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Customer => "Customer",
            Self::Supplier => "Supplier",
            Self::Transporter => "Transporter",
            Self::Expenses => "Expenses",
            Self::Farmer => "Farmer",
            Self::Buyer => "Buyer",
            Self::Trader => "Trader",
            Self::Staff => "Staff / Loader",
            Self::Bank => "Bank",
            Self::Other => "Other",
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Customer => "customer",
            Self::Supplier => "supplier",
            Self::Transporter => "transporter",
            Self::Expenses => "expenses",
            Self::Farmer => "farmer",
            Self::Buyer => "buyer",
            Self::Trader => "trader",
            Self::Staff => "staff",
            Self::Bank => "bank",
            Self::Other => "other",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "customer" => Self::Customer,
            "supplier" => Self::Supplier,
            "transporter" => Self::Transporter,
            "expenses" => Self::Expenses,
            "farmer" => Self::Farmer,
            "buyer" => Self::Buyer,
            "trader" => Self::Trader,
            "staff" => Self::Staff,
            "bank" => Self::Bank,
            _ => Self::Other,
        }
    }

    pub const ALL: [PartyType; 10] = [
        Self::Customer,
        Self::Supplier,
        Self::Transporter,
        Self::Expenses,
        Self::Farmer,
        Self::Buyer,
        Self::Trader,
        Self::Staff,
        Self::Bank,
        Self::Other,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommodityUnit {
    Kg,
    Quintal,
    Bag,
    Crate,
    Box,
    Piece,
}

impl CommodityUnit {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Kg => "kg",
            Self::Quintal => "quintal",
            Self::Bag => "bag",
            Self::Crate => "crate",
            Self::Box => "box",
            Self::Piece => "piece",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::Kg => "kg",
            Self::Quintal => "Quintal",
            Self::Bag => "Bag",
            Self::Crate => "Crate",
            Self::Box => "Box",
            Self::Piece => "Piece",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "quintal" => Self::Quintal,
            "bag" => Self::Bag,
            "crate" => Self::Crate,
            "box" => Self::Box,
            "piece" => Self::Piece,
            _ => Self::Kg,
        }
    }

    pub const ALL: [CommodityUnit; 6] = [
        Self::Kg,
        Self::Crate,
        Self::Box,
        Self::Bag,
        Self::Quintal,
        Self::Piece,
    ];
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Commodity {
    pub id: Uuid,
    pub firm_id: Uuid,
    pub code: Option<String>,
    pub name: String,
    pub unit: CommodityUnit,
    pub default_rate: Decimal,
    pub hsn_code: Option<String>,
    pub gst_rate_pct: Decimal,
    pub notes: Option<String>,
    pub is_active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Firm {
    pub id: Uuid,
    pub name: String,
    pub legal_name: Option<String>,
    pub mandi_name: Option<String>,
    pub address: Option<String>,
    pub city: Option<String>,
    pub state: Option<String>,
    pub phone: Option<String>,
    pub gstin: Option<String>,
    pub license_no: Option<String>,
    pub default_arhat_pct: Decimal,
    pub default_mandi_tax_pct: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Party {
    pub id: Uuid,
    pub firm_id: Uuid,
    pub code: Option<String>,
    pub name: String,
    pub party_type: PartyType,
    pub village_or_city: Option<String>,
    pub phone: Option<String>,
    pub gstin: Option<String>,
    pub opening_balance: Decimal,
    pub opening_side: BalanceSide,
    pub credit_limit: Option<Decimal>,
    pub notes: Option<String>,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccountType {
    Asset,
    Liability,
    Equity,
    Income,
    Expense,
}

impl AccountType {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Asset => "asset",
            Self::Liability => "liability",
            Self::Equity => "equity",
            Self::Income => "income",
            Self::Expense => "expense",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "liability" => Self::Liability,
            "equity" => Self::Equity,
            "income" => Self::Income,
            "expense" => Self::Expense,
            _ => Self::Asset,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccountSubtype {
    Cash,
    Bank,
    Upi,
    Receivable,
    Payable,
    AdvanceUdhaar,
    CommissionIncome,
    TradingSales,
    TradingPurchase,
    MandiFee,
    HamaliExpense,
    Freight,
    General,
}

impl AccountSubtype {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Cash => "cash",
            Self::Bank => "bank",
            Self::Upi => "upi",
            Self::Receivable => "receivable",
            Self::Payable => "payable",
            Self::AdvanceUdhaar => "advance_udhaar",
            Self::CommissionIncome => "commission_income",
            Self::TradingSales => "trading_sales",
            Self::TradingPurchase => "trading_purchase",
            Self::MandiFee => "mandi_fee",
            Self::HamaliExpense => "hamali_expense",
            Self::Freight => "freight",
            Self::General => "general",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "cash" => Self::Cash,
            "bank" => Self::Bank,
            "upi" => Self::Upi,
            "receivable" => Self::Receivable,
            "payable" => Self::Payable,
            "advance_udhaar" => Self::AdvanceUdhaar,
            "commission_income" => Self::CommissionIncome,
            "trading_sales" => Self::TradingSales,
            "trading_purchase" => Self::TradingPurchase,
            "mandi_fee" => Self::MandiFee,
            "hamali_expense" => Self::HamaliExpense,
            "freight" => Self::Freight,
            _ => Self::General,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Account {
    pub id: Uuid,
    pub firm_id: Uuid,
    pub code: String,
    pub name: String,
    pub account_type: AccountType,
    pub subtype: AccountSubtype,
    pub party_id: Option<Uuid>,
    pub opening_balance: Decimal,
    pub opening_side: BalanceSide,
    pub is_system: bool,
    pub is_active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FinancialYear {
    pub id: Uuid,
    pub firm_id: Uuid,
    pub label: String,
    pub start_date: NaiveDate,
    pub end_date: NaiveDate,
    pub is_closed: bool,
}

/// Returns `(label, start_date, end_date)` for the Indian financial year (1 April – 31 March) containing `date`.
pub fn indian_fy_for_date(date: NaiveDate) -> (String, NaiveDate, NaiveDate) {
    let start_year = if date.month() >= 4 {
        date.year()
    } else {
        date.year() - 1
    };
    let end_year = start_year + 1;
    let label = format!("{start_year}-{:02}", end_year % 100);
    let start = NaiveDate::from_ymd_opt(start_year, 4, 1).unwrap_or(date);
    let end = NaiveDate::from_ymd_opt(end_year, 3, 31).unwrap_or(date);
    (label, start, end)
}
