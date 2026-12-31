-- Add dedicated notes field for Receipts, Payments, and Manual Journals
ALTER TABLE vouchers
    ADD COLUMN IF NOT EXISTS notes TEXT NOT NULL DEFAULT '';

-- Rename default account & packaging labels to plain English
UPDATE accounts SET name = 'Cash in Hand' WHERE name = 'Cash in Hand (Galla)';
UPDATE accounts SET name = 'Buyer Receivables' WHERE name = 'Buyer Receivables (Kharedar)';
UPDATE accounts SET name = 'Farmer / Staff Advances' WHERE name = 'Farmer / Staff Advances (Udhaar)';
UPDATE accounts SET name = 'Farmer / Supplier Payables' WHERE name = 'Farmer / Supplier Payables (Kisan)';
UPDATE accounts SET name = 'Commission Income' WHERE name = 'Commission Income (Arhat)';
UPDATE accounts SET name = 'Loading Charges' WHERE name = 'Hamali / Loading Charges';

UPDATE crate_types SET name = 'Gunny Bag' WHERE name = 'Gunny Bag (Bardana)';
