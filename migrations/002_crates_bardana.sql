-- Counts: Crate / Box / Bardana Tracking
-- Tracks returnable plastic crates, wooden fruit boxes, cartons, and gunny bags per party.

CREATE TABLE IF NOT EXISTS crate_types (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    firm_id         UUID NOT NULL REFERENCES firms(id) ON DELETE RESTRICT,
    code            TEXT NOT NULL,
    name            TEXT NOT NULL,
    deposit_rate    NUMERIC(10, 2) NOT NULL DEFAULT 0.00 CHECK (deposit_rate >= 0),
    is_active       BOOLEAN NOT NULL DEFAULT TRUE,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (firm_id, code)
);

CREATE TABLE IF NOT EXISTS crate_movements (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    firm_id         UUID NOT NULL REFERENCES firms(id) ON DELETE RESTRICT,
    movement_no     BIGINT NOT NULL,
    movement_prefix TEXT NOT NULL DEFAULT 'CR',
    movement_date   DATE NOT NULL,
    party_id        UUID NOT NULL REFERENCES parties(id) ON DELETE RESTRICT,
    party_name_snap TEXT NOT NULL,
    crate_type_id   UUID NOT NULL REFERENCES crate_types(id) ON DELETE RESTRICT,
    crate_type_name TEXT NOT NULL,
    movement_type   TEXT NOT NULL CHECK (
                        movement_type IN ('opening', 'issued', 'returned', 'lost_damaged')
                    ),
    quantity        INT NOT NULL CHECK (quantity > 0),
    deposit_rate    NUMERIC(10, 2) NOT NULL DEFAULT 0.00 CHECK (deposit_rate >= 0),
    trade_id        UUID REFERENCES trades(id) ON DELETE RESTRICT,
    notes           TEXT NOT NULL DEFAULT '',
    status          TEXT NOT NULL DEFAULT 'posted' CHECK (status IN ('posted', 'voided')),
    void_reason     TEXT,
    created_by      TEXT NOT NULL DEFAULT 'system',
    workstation     TEXT,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (firm_id, movement_prefix, movement_no)
);

CREATE INDEX IF NOT EXISTS idx_crate_movements_firm_date
    ON crate_movements (firm_id, movement_date DESC, movement_no DESC);
CREATE INDEX IF NOT EXISTS idx_crate_movements_party
    ON crate_movements (party_id, crate_type_id);
