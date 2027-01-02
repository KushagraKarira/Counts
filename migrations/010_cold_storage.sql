-- Cold Storage & Godown Lot Tracking
CREATE TABLE IF NOT EXISTS storage_lots (
    id                      UUID PRIMARY KEY,
    firm_id                 UUID NOT NULL REFERENCES firms(id) ON DELETE CASCADE,
    lot_no                  TEXT NOT NULL,
    party_id                UUID REFERENCES parties(id) ON DELETE SET NULL,
    party_name              TEXT NOT NULL,
    commodity_name          TEXT NOT NULL,
    location                TEXT NOT NULL DEFAULT 'cold_storage',
    chamber                 TEXT,
    inward_date             DATE NOT NULL,
    initial_qty             INTEGER NOT NULL CHECK (initial_qty > 0),
    remaining_qty           INTEGER NOT NULL CHECK (remaining_qty >= 0),
    weight_kg               NUMERIC(14,3) NOT NULL DEFAULT 0,
    rent_rate_per_pkg_day   NUMERIC(14,2) NOT NULL DEFAULT 0,
    status                  TEXT NOT NULL DEFAULT 'in_storage',
    notes                   TEXT NOT NULL DEFAULT '',
    created_by              TEXT NOT NULL,
    created_at              TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS idx_storage_lots_firm ON storage_lots (firm_id, status, inward_date DESC);

CREATE TABLE IF NOT EXISTS storage_movements (
    id              UUID PRIMARY KEY,
    firm_id         UUID NOT NULL REFERENCES firms(id) ON DELETE CASCADE,
    lot_id          UUID NOT NULL REFERENCES storage_lots(id) ON DELETE CASCADE,
    movement_date   DATE NOT NULL,
    qty_out         INTEGER NOT NULL CHECK (qty_out > 0),
    rent_charged    NUMERIC(14,2) NOT NULL DEFAULT 0,
    notes           TEXT NOT NULL DEFAULT '',
    created_by      TEXT NOT NULL,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS idx_storage_movements_lot ON storage_movements (firm_id, lot_id, movement_date DESC);

DROP TRIGGER IF EXISTS trg_storage_lots_notify ON storage_lots;
CREATE TRIGGER trg_storage_lots_notify
    AFTER INSERT OR UPDATE OR DELETE ON storage_lots
    FOR EACH ROW EXECUTE FUNCTION counts_notify_change();

DROP TRIGGER IF EXISTS trg_storage_movements_notify ON storage_movements;
CREATE TRIGGER trg_storage_movements_notify
    AFTER INSERT OR UPDATE OR DELETE ON storage_movements
    FOR EACH ROW EXECUTE FUNCTION counts_notify_change();
