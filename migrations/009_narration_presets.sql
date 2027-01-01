-- Reusable narration presets per firm for quick entry in Receipts & Payments
CREATE TABLE IF NOT EXISTS narration_presets (
    id          UUID PRIMARY KEY,
    firm_id     UUID NOT NULL REFERENCES firms(id) ON DELETE CASCADE,
    kind        TEXT NOT NULL DEFAULT 'all',
    text        TEXT NOT NULL,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (firm_id, text)
);

CREATE INDEX IF NOT EXISTS idx_narration_presets_firm ON narration_presets (firm_id);
