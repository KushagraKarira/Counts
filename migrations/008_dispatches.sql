-- 1. Ensure every firm has a Freight & Transport Expense account (code 5004, subtype 'freight').
INSERT INTO accounts (firm_id, code, name, account_type, subtype, is_system)
SELECT id, '5004', 'Freight & Transport Expense', 'expense', 'freight', TRUE
FROM firms
ON CONFLICT (firm_id, code) DO NOTHING;

-- 2. Transporter / Freight / Vehicle Dispatches (LR / Bilty tracking).
CREATE TABLE IF NOT EXISTS dispatches (
    id                   UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    firm_id              UUID NOT NULL REFERENCES firms(id) ON DELETE RESTRICT,
    dispatch_no          BIGINT NOT NULL,
    dispatch_prefix      TEXT NOT NULL DEFAULT 'LR',
    dispatch_date        DATE NOT NULL,
    vehicle_no           TEXT NOT NULL,
    transporter_party_id UUID REFERENCES parties(id) ON DELETE RESTRICT,
    transporter_name     TEXT,
    driver_name          TEXT NOT NULL DEFAULT '',
    driver_phone         TEXT NOT NULL DEFAULT '',
    origin               TEXT NOT NULL DEFAULT '',
    destination          TEXT NOT NULL DEFAULT '',
    linked_trade_id      UUID REFERENCES trades(id) ON DELETE RESTRICT,
    linked_bill_no       TEXT,
    pkgs_count           INTEGER NOT NULL DEFAULT 0 CHECK (pkgs_count >= 0),
    weight_kg            NUMERIC(12, 3) NOT NULL DEFAULT 0 CHECK (weight_kg >= 0),
    freight_amount       NUMERIC(14, 2) NOT NULL DEFAULT 0 CHECK (freight_amount >= 0),
    hamali_amount        NUMERIC(14, 2) NOT NULL DEFAULT 0 CHECK (hamali_amount >= 0),
    advance_paid         NUMERIC(14, 2) NOT NULL DEFAULT 0 CHECK (advance_paid >= 0),
    payment_mode         TEXT NOT NULL DEFAULT 'cash',
    voucher_id           UUID REFERENCES vouchers(id) ON DELETE RESTRICT,
    notes                TEXT NOT NULL DEFAULT '',
    status               TEXT NOT NULL DEFAULT 'dispatched' CHECK (
                             status IN ('dispatched', 'in_transit', 'delivered', 'voided')
                         ),
    void_reason          TEXT,
    created_by           TEXT NOT NULL DEFAULT 'system',
    workstation          TEXT,
    created_at           TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (firm_id, dispatch_prefix, dispatch_no)
);

CREATE INDEX IF NOT EXISTS idx_dispatches_firm_date ON dispatches (firm_id, dispatch_date DESC, dispatch_no DESC);
CREATE INDEX IF NOT EXISTS idx_dispatches_transporter ON dispatches (transporter_party_id);
CREATE INDEX IF NOT EXISTS idx_dispatches_vehicle ON dispatches (firm_id, vehicle_no);

-- 3. Multi-PC live auto-refresh trigger on dispatches.
DROP TRIGGER IF EXISTS trg_counts_notify ON dispatches;
CREATE TRIGGER trg_counts_notify
    AFTER INSERT OR UPDATE OR DELETE ON dispatches
    FOR EACH STATEMENT
    EXECUTE FUNCTION counts_notify_change();
