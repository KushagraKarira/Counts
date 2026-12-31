-- Counts: Mandi Wholesale Accounting Schema (PostgreSQL 14+)
-- Supports both Commission Agency (Arhtiya) and Direct Wholesale Trading.
-- Uses strict double-entry voucher postings with NUMERIC(14, 2) exact amounts.

CREATE EXTENSION IF NOT EXISTS "pgcrypto";

-- ---------------------------------------------------------------------------
-- 1. Firms & Financial Years (April - March for Indian mandi accounting)
-- ---------------------------------------------------------------------------
CREATE TABLE IF NOT EXISTS firms (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    name            TEXT NOT NULL,
    legal_name      TEXT,
    mandi_name      TEXT,
    address         TEXT,
    city            TEXT,
    state           TEXT,
    phone           TEXT,
    gstin           TEXT,
    license_no      TEXT,          -- APMC / Mandi license number
    default_arhat_pct NUMERIC(6, 3) NOT NULL DEFAULT 0.000,
    default_mandi_tax_pct NUMERIC(6, 3) NOT NULL DEFAULT 0.000,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE IF NOT EXISTS financial_years (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    firm_id         UUID NOT NULL REFERENCES firms(id) ON DELETE RESTRICT,
    label           TEXT NOT NULL, -- e.g. "2026-27"
    start_date      DATE NOT NULL,
    end_date        DATE NOT NULL,
    is_closed       BOOLEAN NOT NULL DEFAULT FALSE,
    CHECK (end_date > start_date),
    UNIQUE (firm_id, label)
);

-- ---------------------------------------------------------------------------
-- 2. Users & Roles (Multi-PC shop access)
-- ---------------------------------------------------------------------------
CREATE TABLE IF NOT EXISTS users (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    firm_id         UUID NOT NULL REFERENCES firms(id) ON DELETE RESTRICT,
    username        TEXT NOT NULL,
    display_name    TEXT NOT NULL,
    role            TEXT NOT NULL CHECK (role IN ('owner', 'accountant', 'billing_clerk')),
    password_hash   TEXT NOT NULL,
    is_active       BOOLEAN NOT NULL DEFAULT TRUE,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (firm_id, username)
);

-- ---------------------------------------------------------------------------
-- 3. Parties (Unified model for Commission Agency & Direct Trading)
-- ---------------------------------------------------------------------------
CREATE TABLE IF NOT EXISTS parties (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    firm_id         UUID NOT NULL REFERENCES firms(id) ON DELETE RESTRICT,
    code            TEXT,
    name            TEXT NOT NULL,
    party_type      TEXT NOT NULL CHECK (
                        party_type IN ('farmer', 'buyer', 'supplier', 'trader', 'staff', 'bank', 'other')
                    ),
    village_or_city TEXT,
    phone           TEXT,
    gstin           TEXT,
    opening_balance NUMERIC(14, 2) NOT NULL DEFAULT 0.00,
    opening_side    TEXT NOT NULL DEFAULT 'dr' CHECK (opening_side IN ('dr', 'cr')),
    credit_limit    NUMERIC(14, 2),
    notes           TEXT,
    is_active       BOOLEAN NOT NULL DEFAULT TRUE,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS idx_parties_firm_name ON parties (firm_id, lower(name));
CREATE INDEX IF NOT EXISTS idx_parties_firm_type ON parties (firm_id, party_type);

-- ---------------------------------------------------------------------------
-- 4. Chart of Accounts (Double-entry ledger accounts)
-- ---------------------------------------------------------------------------
CREATE TABLE IF NOT EXISTS accounts (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    firm_id         UUID NOT NULL REFERENCES firms(id) ON DELETE RESTRICT,
    code            TEXT NOT NULL,
    name            TEXT NOT NULL,
    account_type    TEXT NOT NULL CHECK (
                        account_type IN ('asset', 'liability', 'equity', 'income', 'expense')
                    ),
    subtype         TEXT NOT NULL CHECK (
                        subtype IN (
                            'cash', 'bank', 'upi', 'receivable', 'payable', 'advance_udhaar',
                            'commission_income', 'trading_sales', 'trading_purchase',
                            'mandi_fee', 'hamali_expense', 'freight', 'general'
                        )
                    ),
    party_id        UUID REFERENCES parties(id) ON DELETE RESTRICT,
    opening_balance NUMERIC(14, 2) NOT NULL DEFAULT 0.00,
    opening_side    TEXT NOT NULL DEFAULT 'dr' CHECK (opening_side IN ('dr', 'cr')),
    is_system       BOOLEAN NOT NULL DEFAULT FALSE,
    is_active       BOOLEAN NOT NULL DEFAULT TRUE,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (firm_id, code)
);

-- ---------------------------------------------------------------------------
-- 5. Cashbook / Daybook Vouchers (Double-entry)
-- ---------------------------------------------------------------------------
CREATE TABLE IF NOT EXISTS vouchers (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    firm_id         UUID NOT NULL REFERENCES firms(id) ON DELETE RESTRICT,
    fy_id           UUID REFERENCES financial_years(id) ON DELETE RESTRICT,
    voucher_no      BIGINT NOT NULL,
    voucher_prefix  TEXT NOT NULL DEFAULT 'CB',
    voucher_date    DATE NOT NULL,
    voucher_type    TEXT NOT NULL CHECK (
                        voucher_type IN ('receipt', 'payment', 'advance_udhaar', 'contra', 'journal')
                    ),
    payment_mode    TEXT NOT NULL CHECK (
                        payment_mode IN ('cash', 'upi', 'bank_transfer', 'cheque', 'mixed')
                    ),
    party_id        UUID REFERENCES parties(id) ON DELETE RESTRICT,
    party_name_snap TEXT,          -- Snapshot for historical receipts
    amount          NUMERIC(14, 2) NOT NULL CHECK (amount > 0),
    reference_no    TEXT,          -- UTR / Cheque no / Parchi ref
    narration       TEXT NOT NULL DEFAULT '',
    status          TEXT NOT NULL DEFAULT 'posted' CHECK (status IN ('posted', 'voided')),
    void_reason     TEXT,
    created_by      TEXT NOT NULL DEFAULT 'system',
    workstation     TEXT,          -- Hostname / PC label for multi-PC audit
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (firm_id, voucher_prefix, voucher_no)
);

CREATE INDEX IF NOT EXISTS idx_vouchers_firm_date ON vouchers (firm_id, voucher_date DESC, voucher_no DESC);
CREATE INDEX IF NOT EXISTS idx_vouchers_party ON vouchers (party_id) WHERE party_id IS NOT NULL;

CREATE TABLE IF NOT EXISTS voucher_entries (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    voucher_id      UUID NOT NULL REFERENCES vouchers(id) ON DELETE CASCADE,
    line_no         INT NOT NULL,
    account_id      UUID NOT NULL REFERENCES accounts(id) ON DELETE RESTRICT,
    party_id        UUID REFERENCES parties(id) ON DELETE RESTRICT,
    debit           NUMERIC(14, 2) NOT NULL DEFAULT 0.00 CHECK (debit >= 0),
    credit          NUMERIC(14, 2) NOT NULL DEFAULT 0.00 CHECK (credit >= 0),
    memo            TEXT,
    CHECK ((debit > 0 AND credit = 0) OR (credit > 0 AND debit = 0)),
    UNIQUE (voucher_id, line_no)
);

CREATE INDEX IF NOT EXISTS idx_voucher_entries_account ON voucher_entries (account_id);
CREATE INDEX IF NOT EXISTS idx_voucher_entries_party ON voucher_entries (party_id) WHERE party_id IS NOT NULL;

-- ---------------------------------------------------------------------------
-- 6. Commodities, Charges & Trades (Schema ready for Billing / Auction module)
-- ---------------------------------------------------------------------------
CREATE TABLE IF NOT EXISTS commodities (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    firm_id         UUID NOT NULL REFERENCES firms(id) ON DELETE RESTRICT,
    name            TEXT NOT NULL,
    unit            TEXT NOT NULL DEFAULT 'kg' CHECK (unit IN ('kg', 'quintal', 'bag', 'crate', 'box', 'piece')),
    hsn_code        TEXT,
    gst_rate_pct    NUMERIC(5, 2) NOT NULL DEFAULT 0.00,
    is_active       BOOLEAN NOT NULL DEFAULT TRUE,
    UNIQUE (firm_id, name)
);

CREATE TABLE IF NOT EXISTS charge_types (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    firm_id         UUID NOT NULL REFERENCES firms(id) ON DELETE RESTRICT,
    code            TEXT NOT NULL, -- e.g. 'ARHAT', 'MANDI_TAX', 'HAMALI', 'TULAI', 'BARDANA'
    name            TEXT NOT NULL,
    calc_mode       TEXT NOT NULL CHECK (calc_mode IN ('percent', 'per_unit', 'per_bag', 'flat')),
    default_rate    NUMERIC(10, 3) NOT NULL DEFAULT 0.000,
    applies_to      TEXT NOT NULL CHECK (applies_to IN ('seller', 'buyer', 'both')),
    account_id      UUID REFERENCES accounts(id) ON DELETE RESTRICT,
    UNIQUE (firm_id, code)
);

CREATE TABLE IF NOT EXISTS trades (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    firm_id         UUID NOT NULL REFERENCES firms(id) ON DELETE RESTRICT,
    bill_no         BIGINT NOT NULL,
    bill_prefix     TEXT NOT NULL DEFAULT 'PT', -- PT = Patti, INV = Invoice, PUR = Purchase
    trade_date      DATE NOT NULL,
    trade_mode      TEXT NOT NULL CHECK (
                        trade_mode IN ('commission_agency', 'direct_purchase', 'direct_sale')
                    ),
    seller_party_id UUID REFERENCES parties(id) ON DELETE RESTRICT,
    buyer_party_id  UUID REFERENCES parties(id) ON DELETE RESTRICT,
    gross_amount    NUMERIC(14, 2) NOT NULL DEFAULT 0.00,
    total_charges   NUMERIC(14, 2) NOT NULL DEFAULT 0.00,
    net_amount      NUMERIC(14, 2) NOT NULL DEFAULT 0.00,
    voucher_id      UUID REFERENCES vouchers(id) ON DELETE RESTRICT,
    status          TEXT NOT NULL DEFAULT 'posted' CHECK (status IN ('draft', 'posted', 'voided')),
    notes           TEXT,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (firm_id, bill_prefix, bill_no)
);

CREATE TABLE IF NOT EXISTS trade_lines (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    trade_id        UUID NOT NULL REFERENCES trades(id) ON DELETE CASCADE,
    line_no         INT NOT NULL,
    commodity_id    UUID REFERENCES commodities(id) ON DELETE RESTRICT,
    commodity_name  TEXT NOT NULL,
    lot_no          TEXT,
    bags_or_crates  INT NOT NULL DEFAULT 0,
    gross_weight    NUMERIC(12, 3) NOT NULL DEFAULT 0.000,
    tare_weight     NUMERIC(12, 3) NOT NULL DEFAULT 0.000,
    net_weight      NUMERIC(12, 3) NOT NULL DEFAULT 0.000,
    rate            NUMERIC(12, 2) NOT NULL DEFAULT 0.00,
    amount          NUMERIC(14, 2) NOT NULL DEFAULT 0.00,
    UNIQUE (trade_id, line_no)
);

CREATE TABLE IF NOT EXISTS trade_charges (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    trade_id        UUID NOT NULL REFERENCES trades(id) ON DELETE CASCADE,
    charge_type_id  UUID REFERENCES charge_types(id) ON DELETE RESTRICT,
    label           TEXT NOT NULL,
    side            TEXT NOT NULL CHECK (side IN ('add_to_buyer', 'deduct_from_seller', 'firm_expense')),
    amount          NUMERIC(14, 2) NOT NULL
);

-- ---------------------------------------------------------------------------
-- 7. Immutable Audit Log (Multi-PC accountability)
-- ---------------------------------------------------------------------------
CREATE TABLE IF NOT EXISTS audit_log (
    id              BIGSERIAL PRIMARY KEY,
    firm_id         UUID NOT NULL REFERENCES firms(id) ON DELETE RESTRICT,
    entity_type     TEXT NOT NULL,
    entity_id       UUID,
    action          TEXT NOT NULL, -- 'create', 'void', 'update', 'print'
    actor           TEXT NOT NULL DEFAULT 'system',
    workstation     TEXT,
    details         JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS idx_audit_log_firm_created ON audit_log (firm_id, created_at DESC);
