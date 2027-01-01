-- Bill-wise payment & receipt allocations against posted trade bills.
-- Supports both sides of Commission Agency bills ('receivable' for buyer, 'payable' for seller),
-- as well as Direct Sale ('receivable') and Direct Purchase ('payable').

CREATE TABLE IF NOT EXISTS voucher_bill_allocations (
    id          UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    firm_id     UUID NOT NULL REFERENCES firms(id) ON DELETE RESTRICT,
    voucher_id  UUID NOT NULL REFERENCES vouchers(id) ON DELETE CASCADE,
    trade_id    UUID NOT NULL REFERENCES trades(id) ON DELETE RESTRICT,
    party_id    UUID NOT NULL REFERENCES parties(id) ON DELETE RESTRICT,
    side        TEXT NOT NULL CHECK (side IN ('receivable', 'payable')),
    amount      NUMERIC(14, 2) NOT NULL CHECK (amount > 0),
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (voucher_id, trade_id, side)
);

CREATE INDEX IF NOT EXISTS idx_bill_alloc_trade ON voucher_bill_allocations (trade_id, side);
CREATE INDEX IF NOT EXISTS idx_bill_alloc_party ON voucher_bill_allocations (firm_id, party_id, side);
CREATE INDEX IF NOT EXISTS idx_bill_alloc_voucher ON voucher_bill_allocations (voucher_id);
