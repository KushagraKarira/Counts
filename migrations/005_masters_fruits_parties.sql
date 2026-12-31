-- Expand party types to explicitly support Customer, Supplier, Transporter, Expenses
-- while keeping all existing values valid for backwards compatibility.
DO $$
DECLARE
    con_name TEXT;
BEGIN
    SELECT c.conname INTO con_name
    FROM pg_constraint c
    JOIN pg_class t ON c.conrelid = t.oid
    WHERE t.relname = 'parties'
      AND c.contype = 'c'
      AND pg_get_constraintdef(c.oid) LIKE '%party_type%';
    IF con_name IS NOT NULL THEN
        EXECUTE format('ALTER TABLE parties DROP CONSTRAINT %I', con_name);
    END IF;
END $$;

ALTER TABLE parties
    ADD CONSTRAINT parties_party_type_check CHECK (
        party_type IN (
            'customer', 'supplier', 'transporter', 'expenses',
            'farmer', 'buyer', 'trader', 'staff', 'bank', 'other'
        )
    );

-- Enhance commodities (Fruits master catalog) with default rate and optional notes.
ALTER TABLE commodities
    ADD COLUMN IF NOT EXISTS default_rate NUMERIC(12, 2) NOT NULL DEFAULT 0.00;

ALTER TABLE commodities
    ADD COLUMN IF NOT EXISTS notes TEXT;
