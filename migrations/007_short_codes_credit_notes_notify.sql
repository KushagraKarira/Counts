-- 1. Add short form / code column to commodities (fruits) for fast short-form search.
ALTER TABLE commodities
    ADD COLUMN IF NOT EXISTS code TEXT;

UPDATE commodities SET code = 'AM' WHERE code IS NULL AND lower(name) = 'alphonso mango';
UPDATE commodities SET code = 'NG' WHERE code IS NULL AND lower(name) = 'nashik grapes';
UPDATE commodities SET code = 'SA' WHERE code IS NULL AND lower(name) = 'shimla apple';
UPDATE commodities SET code = 'BN' WHERE code IS NULL AND lower(name) = 'banana';
UPDATE commodities SET code = 'PM' WHERE code IS NULL AND lower(name) = 'pomegranate';
UPDATE commodities SET code = 'KN' WHERE code IS NULL AND lower(name) = 'kinnow';

-- 2. Credit Notes & Debit Notes (Sale Returns, Purchase Returns, Rate-Difference Adjustments).
CREATE TABLE IF NOT EXISTS credit_notes (
    id                UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    firm_id           UUID NOT NULL REFERENCES firms(id) ON DELETE RESTRICT,
    note_no           BIGINT NOT NULL,
    note_prefix       TEXT NOT NULL DEFAULT 'CN',
    note_date         DATE NOT NULL,
    note_type         TEXT NOT NULL CHECK (
                          note_type IN ('sale_return', 'purchase_return', 'rate_diff_sale', 'rate_diff_purchase')
                      ),
    party_id          UUID NOT NULL REFERENCES parties(id) ON DELETE RESTRICT,
    party_name_snap   TEXT NOT NULL,
    original_trade_id UUID REFERENCES trades(id) ON DELETE RESTRICT,
    original_bill_no  TEXT,
    amount            NUMERIC(14, 2) NOT NULL CHECK (amount > 0),
    reason            TEXT NOT NULL DEFAULT '',
    notes             TEXT NOT NULL DEFAULT '',
    voucher_id        UUID REFERENCES vouchers(id) ON DELETE RESTRICT,
    status            TEXT NOT NULL DEFAULT 'posted' CHECK (status IN ('posted', 'voided')),
    void_reason       TEXT,
    created_by        TEXT NOT NULL DEFAULT 'system',
    workstation       TEXT,
    created_at        TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (firm_id, note_prefix, note_no)
);

CREATE INDEX IF NOT EXISTS idx_credit_notes_firm_date ON credit_notes (firm_id, note_date DESC, note_no DESC);
CREATE INDEX IF NOT EXISTS idx_credit_notes_party ON credit_notes (party_id);

-- 3. Multi-PC live auto-refresh via PostgreSQL LISTEN / NOTIFY.
CREATE OR REPLACE FUNCTION counts_notify_change()
RETURNS trigger AS $$
BEGIN
    PERFORM pg_notify('counts_changes', TG_TABLE_NAME);
    RETURN NULL;
END;
$$ LANGUAGE plpgsql;

DO $$
DECLARE
    tbl TEXT;
BEGIN
    FOREACH tbl IN ARRAY ARRAY[
        'vouchers',
        'trades',
        'voucher_bill_allocations',
        'credit_notes',
        'crate_movements',
        'crate_types',
        'parties',
        'commodities',
        'firms',
        'users'
    ]
    LOOP
        EXECUTE format('DROP TRIGGER IF EXISTS trg_counts_notify ON %I', tbl);
        EXECUTE format(
            'CREATE TRIGGER trg_counts_notify AFTER INSERT OR UPDATE OR DELETE ON %I FOR EACH STATEMENT EXECUTE FUNCTION counts_notify_change()',
            tbl
        );
    END LOOP;
END $$;
