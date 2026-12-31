-- Counts: Staff Roles (emp, accountant, admin, root) & MIS tracking metadata

ALTER TABLE users
    ADD COLUMN IF NOT EXISTS last_login_at TIMESTAMPTZ;

-- Migrate any legacy role constraint/values safely to ('emp', 'accountant', 'admin', 'root')
DO $$
DECLARE
    con_name TEXT;
BEGIN
    SELECT c.conname INTO con_name
    FROM pg_constraint c
    JOIN pg_class t ON t.oid = c.conrelid
    WHERE t.relname = 'users'
      AND c.contype = 'c'
      AND pg_get_constraintdef(c.oid) LIKE '%role%';

    IF con_name IS NOT NULL THEN
        EXECUTE format('ALTER TABLE users DROP CONSTRAINT %I', con_name);
    END IF;
END $$;

UPDATE users SET role = 'root' WHERE role = 'owner';
UPDATE users SET role = 'emp' WHERE role = 'billing_clerk';

ALTER TABLE users
    ADD CONSTRAINT users_role_check
    CHECK (role IN ('emp', 'accountant', 'admin', 'root'));

CREATE INDEX IF NOT EXISTS idx_trades_firm_date_mode
    ON trades (firm_id, trade_date DESC, trade_mode);
