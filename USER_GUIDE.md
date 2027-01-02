# Counts — User Guide

Welcome to **Counts**, a desktop accounting and operations app built for **mandi wholesale & commission agents**.

---

## 1. First-Run Setup & Signing In

1. **Database Connection:** On first launch, enter your PostgreSQL server host, port, database name, and user (see [INSTALL/INSTALL.md](INSTALL/INSTALL.md) for server setup). Enable **Remember password** and **Auto-connect** so counter PCs connect automatically on startup.
2. **Create Initial Admin:** On a fresh database, you will be asked to create your shop's initial `admin` account. Passwords are optional for staff accounts if you want fast counter switching, or can be set anytime.
3. **Staff Roles:**
   - **`emp`** — Read-only access (view bills, ledgers, crates, stock).
   - **`accountant`** — Read & write access (Receipts, Payments, Purchase, Sale, Credit Notes, Journal, Bank Rec., Crates, Cold & Godown, Dispatch).
   - **`admin`** — Full access including **MIS Dashboard**, **Reports & Financials**, **Parties & Fruits**, **Staff & Roles**, Financial Year close, and Backup/Restore.

---

## 2. Populating Your Shop (Bulk CSV Import)

To quickly load your **fruits, customers, suppliers, transporters, direct & indirect expenses, and narration presets**:

1. Open **Parties & Fruits** (`F11`).
2. Click **CSV Template** to save a copy of [`templates/counts_bulk_import_template.csv`](templates/counts_bulk_import_template.csv).
3. Fill the sheet in Excel or LibreOffice Calc using the `kind` column:
   - `fruit` — `code`, `name`, `unit_or_side` (`kg`, `crate`, `box`, `bag`, `dozen`), `rate_or_opening` (default rate), `notes`
   - `customer` / `supplier` / `transporter` — `code`, `name`, `unit_or_side` (`Dr` or `Cr`), `rate_or_opening` (opening balance), `credit_limit`, `phone`, `city`, `notes`
   - `direct_expense` / `indirect_expense` — `code` (optional), `name`, `rate_or_opening` (opening balance), `notes`
   - `narration` — `name` (preset text shown in the **Preset** dropdown on Receipts & Payments)
4. Click **Bulk Import CSV…** and choose your `.csv` file. All rows are imported in a single transaction and control account openings sync automatically.

---

## 3. Multi-Firm / Branch Switcher

- Use the **Branch / Firm** dropdown in the top-left sidebar to switch between sister firms or mandi branches in the same database.
- Each branch has completely isolated parties, fruits, bills, ledgers, crates, storage lots, and staff accounts.
- `admin` users can click **`+`** next to the dropdown to create a new branch with default chart of accounts and fruits pre-seeded.

---

## 4. Daily Counter Workflows

### Receipts (`F1`) & Payments (`F2`)
- **Single Entry:** Search party by name, short code, or initials; pick Cash/Bank/UPI; enter date, amount, reference #, narration (or choose from **Preset**), and notes. Press `Ctrl+S` to save.
- **Bill-wise Allocation:** When recording a Receipt or Payment for a party with open bills, allocate the amount against specific pending invoices.
- **Bulk Receipts / Payments:** Switch to **Bulk** mode to enter multiple counter receipts/payments in one grid and post together.
- **Print & Save:** Every voucher has **Slip** (thermal preview), **Save** (saves PDF), **Print** (prints half-A4 / A5 split across pages), and **Void**.

### Purchase (`F3`) & Sale (`F4`)
- **Single / Bulk / Commission Agency (Patti):**
  - **Direct Purchase / Direct Sale:** Enter multiple fruit lines (quick-pick from your Fruits catalog, gross/tare/net weight, rate, or per-crate billing when weight is `0`).
  - **Commission Agency (Patti):** Select both Seller/Farmer and Buyer, add Arhat %, Mandi Tax %, Loading/Hamali, and post balanced seller, buyer, and commission entries in one shot.
- **Credit Limit Reminder:** When selecting a buyer on Sale/Auction, Counts automatically warns you if they are at `>= 80%` or `> 100%` of their configured credit limit.
- **Save, Print & WhatsApp:** Use **Save** (PDF), **Print** (half-A4 multi-page), **Slip** (58mm/80mm thermal ESC/POS), or **WA / WhatsApp** (saves invoice PDF and opens WhatsApp pre-filled with the bill summary and party phone).

### Credit & Debit Notes
- Issue **Credit Notes** (sales return / rate difference) or **Debit Notes** (purchase return / claim) linked to a party and optional original bill. Automatically updates party ledger, ageing, and P&L.

### Journal (`F5`) & Bank Reconciliation
- **Journal & Daybook:** Post manual balanced double-entry journals (`Dr == Cr`), inspect line items, save/print voucher PDFs, or void entries.
- **Bank Reconciliation (CSV):** Switch to the **Bank Reconciliation (CSV)** sub-tab, select your Bank/UPI account, and click **Import Bank CSV…**. Counts auto-matches bank rows against posted Receipts & Payments by amount and date (±3 days) and highlights unmatched bank entries and uncleared book vouchers.

---

## 5. Ledgers, Ageing & Operations

### Party Ledger (`F6`)
- Search parties by name, short code, or initials.
- Toggle **Purchase & Sale Only** vs **Full Ledger** and **Detailed** (shows item lines & charges) vs **Summary**.
- Export via **Save** (PDF), **Print** (half-A4 multi-page), **CSV**, or **WhatsApp** (saves statement PDF and opens WhatsApp).
- Parties near or over their credit limit show `LIMIT X%` / `OVER LIMIT` badges and a **Send Limit Reminder (WhatsApp)** button.

### Ageing & Bills (`F12`)
- View **Receivables**, **Payables**, and **Open Bills** bucketed by `0–7d`, `8–15d`, `16–30d`, `31–60d`, and `60+d`.
- Use **Settle** to jump straight into Receipt/Payment pre-filled with the party & bill.
- Use **Credit Limit Reminders** or **WhatsApp Queue** to send one-click payment reminders to overdue buyers.

### Crates & Boxes (`F7`)
- Track returnable plastic crates, wooden boxes, cartons, and gunny bags issued, returned, or settled with deposit per party.

### Cold & Godown
- Record inward fruit lots into **Cold Storage**, **Godown**, or **Shop Floor** with chamber/rack, quantity, weight, and daily rent rate (`Rs/pkg/day`).
- Record **Outward** dispatches with automatic days-stored and rent calculation.

### Dispatch & LR
- Record transporter/vehicle dispatches, freight, advance paid, and print/save Lorry Receipts (LR) or 58mm/80mm thermal slips.

---

## 6. Admin Reports, Staff & Settings

- **MIS Dashboard (`F8`):** Live Fruit Stock (purchased, sold, commission, live balance, est. stock value), All Batches, Crates overview, and Audit Trail.
- **Reports & Financials (`F10`):** Daily Summary & Z-Report slip, Profit & Loss, Balance Sheet, Trial Balance, and Expense Breakdown.
- **Staff & Roles (`F9`):** Create, edit, change/clear passwords, or delete staff accounts.
- **Settings & Updates:**
  - **Theme:** Auto (follow OS), Light, or Dark.
  - **Thermal Printer:** Configure 58mm (Seznik DEV) or 80mm, OS queue / device node / raw TCP (`IP:9100`), copies, and auto-cut.
  - **Financial Year:** Close the current FY and roll opening balances into the new `1 April – 31 March` year.
  - **Backup & Restore:** One-click JSON backup, restore with confirmation preview, and **Scheduled Auto-Backup Every Hour** with configurable folder and retention count.

---

## 7. Keyboard Shortcuts

| Shortcut | Action |
| :--- | :--- |
| `F1` | Receipts |
| `F2` | Payments |
| `F3` | Purchase |
| `F4` | Sale |
| `F5` | Journal & Bank Rec. |
| `F6` | Ledger |
| `F7` | Crates & Boxes |
| `F8` | MIS Dashboard (`admin`) |
| `F9` | Staff & Roles (`admin`) |
| `F10` | Reports & Financials (`admin`) |
| `F11` | Parties & Fruits (`admin`) |
| `F12` | Ageing & Bills |
| `Ctrl+S` | Save current Receipt / Payment / Purchase / Sale form |
| `Esc` | Dismiss confirmation modals |
