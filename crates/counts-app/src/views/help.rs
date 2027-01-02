use crate::theme::{Palette, search_input, semibold_text, sub_tab_button};
use eframe::egui::{self, CornerRadius, RichText, Stroke};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HelpTopic {
    #[default]
    QuickStart,
    Transactions,
    LedgersAndOps,
    ReportsAndBackup,
    Shortcuts,
}

#[derive(Default)]
pub struct HelpState {
    pub topic: HelpTopic,
    pub search: String,
}

struct HelpSection {
    topic: HelpTopic,
    title: &'static str,
    summary: &'static str,
    steps: &'static [&'static str],
}

const HELP_SECTIONS: &[HelpSection] = &[
    HelpSection {
        topic: HelpTopic::QuickStart,
        title: "1. Connecting & Counter Setup",
        summary: "Point every counter PC to one shared PostgreSQL database so all updates sync live across machines.",
        steps: &[
            "On launch, enter your server IP (e.g. 192.168.1.31), port 5432, database name, and user credentials.",
            "Enable 'Remember password & auto-connect' so future startups connect directly to login.",
            "On a fresh database, create your initial Admin user (passwords are optional for quick counter sign-in).",
            "Optionally set a Default Login User in Settings -> General to prefill your username at login.",
        ],
    },
    HelpSection {
        topic: HelpTopic::QuickStart,
        title: "2. Staff Roles & Permissions",
        summary: "Role-based access ensures counter speed while keeping sensitive settings protected.",
        steps: &[
            "emp (Read-only): View bills, receipts, payments, party ledgers, ageing, crates, and stock.",
            "accountant (Read & Write): Record Receipts, Payments, Purchases, Sales, Credit Notes, Journal, Crates, Cold Store, and Dispatch.",
            "admin (Full Operations): Everything above plus MIS Dashboard, Financial Reports, Parties & Fruits CSV Import, Staff management, Financial Year closing, and Backup/Restore.",
        ],
    },
    HelpSection {
        topic: HelpTopic::QuickStart,
        title: "3. Bulk CSV Import (Fruits, Parties, Expenses & Narrations)",
        summary: "Populate a new firm in seconds instead of adding entries one by one.",
        steps: &[
            "Go to Parties & Fruits (F11) and click 'CSV Template' to save a ready-to-edit sample sheet.",
            "Fill rows using the kind column: fruit, customer, supplier, transporter, direct_expense, indirect_expense, or narration.",
            "Click 'Bulk Import CSV...' to load all records atomically with automatic control-account opening sync.",
        ],
    },
    HelpSection {
        topic: HelpTopic::QuickStart,
        title: "4. Multi-Firm / Branch Switcher",
        summary: "Manage multiple firms or mandi shops from the same database with strict data isolation.",
        steps: &[
            "Use the Branch / Firm dropdown at the top-left of the sidebar to switch between firms.",
            "Admins can click '+' next to the switcher to create a new firm with default accounts, crates, fruits, and premade narrations pre-seeded.",
        ],
    },
    HelpSection {
        topic: HelpTopic::Transactions,
        title: "1. Receipts (F1) & Payments (F2)",
        summary: "Fast cash, bank, and UPI settlement entry with premade narration autofill and bill allocation.",
        steps: &[
            "Type any party's short code, initials, or name in the searchable Party picker (press Tab/Enter to autofill the top match).",
            "In Narration, open the dropdown or type keywords like 'cash', 'upi', 'farmer', or 'freight' and press Tab/Enter to autofill premade mandi narrations.",
            "Allocate amounts against pending bills with 'Auto-Fill Oldest First' or leave unallocated on account.",
            "Use 'Save & Print' for instant half-A4 slip printing, or click 'Repeat' on any past row to copy it into a new voucher.",
        ],
    },
    HelpSection {
        topic: HelpTopic::Transactions,
        title: "2. Purchase (F3) & Sale (F4)",
        summary: "Single, multi-party Bulk Grid, and Commission Agency (Patti) billing.",
        steps: &[
            "Direct Purchase: Select vendor, pick fruits (with autofill & default rates), enter quantity/weights/rates, or use Bulk mode for multi-vendor mandi lots.",
            "Direct Sale: The fruit picker shows live in-stock lots with supplier, purchase date, purchase rate, and remaining qty.",
            "Inline Rate Intelligence: See the clickable 'Last: Rs ...' rate chip for that customer/vendor and an automatic red alert if a Sale rate is below purchase cost.",
            "Commission (Patti): Pick both Seller and Buyer, click 'Auto Commission & Tax', and post balanced entries in one click.",
            "Use 'Save & Print' to print immediately, or 'Save & WA' to export PDF and open WhatsApp pre-filled for the party.",
        ],
    },
    HelpSection {
        topic: HelpTopic::Transactions,
        title: "3. Credit/Debit Notes & Manual Journal (F5)",
        summary: "Handle returns, rate adjustments, and bank statement reconciliation.",
        steps: &[
            "Credit Notes / Debit Notes: Adjust sales/purchase returns against an optional original bill; updates party ledger, ageing, and P&L automatically.",
            "Manual Journal: Post balanced double-entry vouchers (Total Dr == Total Cr) using premade narration autofill and Ctrl+S.",
            "Bank Reconciliation (CSV): Under Journal -> Bank Reconciliation, pick your Bank/UPI account and import your CSV to auto-match receipts and payments.",
        ],
    },
    HelpSection {
        topic: HelpTopic::LedgersAndOps,
        title: "1. Party Ledger (F6) & Overdue Ageing (F12)",
        summary: "Instant Dr/Cr statements, credit limit tracking, and WhatsApp payment reminders.",
        steps: &[
            "Filter statements by period presets or calendar selectors, and toggle 'Purchase & Sale Only' vs 'Full Ledger' or 'Detailed' vs 'Summary'.",
            "Export with Save (A4 PDF), Print (half-A4 across pages), CSV, or WhatsApp (saves PDF and opens chat with balance summary).",
            "In Ageing (F12), review Receivables/Payables across 0-7d, 8-15d, 16-30d, 31-60d, and 60+d buckets and click 'Settle' to prefill a Receipt/Payment.",
        ],
    },
    HelpSection {
        topic: HelpTopic::LedgersAndOps,
        title: "2. Crates (F7), Cold Store & Dispatch",
        summary: "Complete operational tracking alongside financial accounting.",
        steps: &[
            "Crates & Boxes: Track issued, returned, and lost plastic crates/wooden boxes and deposit values per party.",
            "Cold Store & Godown: Log inward fruit lots with chamber/rack and daily rent rate; outward dispatch auto-calculates days stored and rent.",
            "Dispatch & LR: Track vehicle numbers, transporters, drivers, freight, hamali, and advances, with instant PDF/Thermal LR slips.",
        ],
    },
    HelpSection {
        topic: HelpTopic::ReportsAndBackup,
        title: "1. MIS Dashboard (F8) & Financial Reports (F10)",
        summary: "Real-time batch profitability, live fruit stock, and Schedule III financial statements.",
        steps: &[
            "MIS Dashboard: Inspect Live Stock, All Batches (weight/rate/P&L), Party-wise Fruit Price History, Crates summary, and full user Audit Trail.",
            "Reports (F10): View Day Summary & Z-Report slip, Profit & Loss, Balance Sheet, Schedule III Grouping, Cash Flow Statement, Trial Balance, and Expense Breakdown.",
        ],
    },
    HelpSection {
        topic: HelpTopic::ReportsAndBackup,
        title: "2. Thermal Printer, Backups & Financial Year Close",
        summary: "Keep hardware slips reliable and accounting data safely backed up.",
        steps: &[
            "Thermal Printer (Settings -> Printer): Choose 58mm or 80mm, OS Queue / Device Node / Raw TCP (IP:9100), copies, and auto-cut; click 'Test Print' to verify.",
            "Backups (Settings -> Backup & DB): Export manual JSON snapshots, restore with pre-restore preview confirmation, enable Hourly Auto-Backup with retention count, or click 'Open Folder'.",
            "Financial Year Close (Settings -> Firm & Year): Locks the ended year and rolls closing balances cleanly into the new 1 April - 31 March financial year.",
        ],
    },
];

const SHORTCUTS: &[(&str, &str)] = &[
    ("F1", "Receipts"),
    ("F2", "Payments"),
    ("F3", "Purchase"),
    ("F4", "Sale"),
    ("F5", "Journal & Bank Reconciliation"),
    ("F6", "Party Ledger"),
    ("F7", "Crates & Boxes"),
    ("F8", "MIS Dashboard (admin)"),
    ("F9", "Staff & Roles (admin)"),
    ("F10", "Reports & Financials (admin)"),
    ("F11", "Parties & Fruits (admin)"),
    ("F12", "Ageing & Open Bills"),
    ("Ctrl + N", "Open / toggle new entry form on active screen"),
    ("Ctrl + S", "Save / post active entry form (Receipts, Payments, Purchase, Sale, Journal, Dispatch)"),
    ("Ctrl + P", "Print current statement, report, or active/latest bill slip"),
    ("Ctrl + F", "Focus search box on active screen"),
    ("Ctrl + R", "Refresh data from database"),
    ("Tab / Enter", "Autofill top match in Party, Fruit, Inventory, and Narration dropdowns"),
    ("Esc", "Close active confirmation dialog"),
];

pub fn show(ui: &mut egui::Ui, state: &mut HelpState, p: Palette) {
    ui.horizontal_wrapped(|ui| {
        ui.vertical(|ui| {
            ui.label(RichText::new("Help & User Guide").size(22.0).strong());
            ui.label(
                RichText::new("Step-by-step instructions, workflows, and keyboard shortcuts")
                    .size(12.0)
                    .color(p.text_muted),
            );
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            search_input(ui, &mut state.search, 230.0, "Search help topics...");
        });
    });

    ui.add_space(10.0);

    let q = state.search.trim().to_lowercase();
    if q.is_empty() {
        ui.horizontal_wrapped(|ui| {
            for (topic, label) in [
                (HelpTopic::QuickStart, "Quick Start & Setup"),
                (HelpTopic::Transactions, "Vouchers & Billing"),
                (HelpTopic::LedgersAndOps, "Ledgers & Ops"),
                (HelpTopic::ReportsAndBackup, "Reports & Backups"),
                (HelpTopic::Shortcuts, "Shortcuts"),
            ] {
                if sub_tab_button(ui, state.topic == topic, label, p).clicked() {
                    state.topic = topic;
                }
            }
        });
        ui.add_space(10.0);
    }

    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if q.is_empty() && state.topic == HelpTopic::Shortcuts {
                show_shortcuts_card(ui, p, "");
                return;
            }

            let mut matched_any = false;
            for sec in HELP_SECTIONS {
                let topic_match = !q.is_empty() || sec.topic == state.topic;
                if !topic_match {
                    continue;
                }
                if !q.is_empty() {
                    let hay = format!(
                        "{} {} {}",
                        sec.title,
                        sec.summary,
                        sec.steps.join(" ")
                    )
                    .to_lowercase();
                    if !hay.contains(&q) {
                        continue;
                    }
                }
                matched_any = true;
                egui::Frame::new()
                    .fill(p.bg_card)
                    .stroke(Stroke::new(1.0, p.border))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(egui::Margin::same(16))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(semibold_text(sec.title, 15.0, p.text_primary));
                        ui.add_space(2.0);
                        ui.label(RichText::new(sec.summary).size(12.0).color(p.text_muted));
                        ui.add_space(8.0);
                        for step in sec.steps {
                            ui.horizontal_top(|ui| {
                                ui.label(RichText::new("•").strong().color(p.accent));
                                ui.add(egui::Label::new(RichText::new(*step).size(12.5)).wrap());
                            });
                            ui.add_space(3.0);
                        }
                    });
                ui.add_space(10.0);
            }

            if !q.is_empty() {
                let shortcut_hit = SHORTCUTS
                    .iter()
                    .any(|(k, d)| k.to_lowercase().contains(&q) || d.to_lowercase().contains(&q));
                if shortcut_hit {
                    matched_any = true;
                    show_shortcuts_card(ui, p, &q);
                }
            }

            if !matched_any {
                ui.add_space(20.0);
                ui.vertical_centered(|ui| {
                    ui.label(
                        RichText::new("No help topics match your search.")
                            .size(13.0)
                            .color(p.text_muted),
                    );
                });
            }
        });
}

fn show_shortcuts_card(ui: &mut egui::Ui, p: Palette, filter: &str) {
    egui::Frame::new()
        .fill(p.bg_card)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(egui::Margin::same(16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(semibold_text("Keyboard Shortcuts", 15.0, p.text_primary));
            ui.add_space(8.0);
            egui::Grid::new("help_shortcuts_grid")
                .striped(true)
                .spacing([24.0, 7.0])
                .show(ui, |ui| {
                    ui.label(RichText::new("Shortcut").strong().size(12.0).color(p.text_muted));
                    ui.label(RichText::new("Action").strong().size(12.0).color(p.text_muted));
                    ui.end_row();
                    for (key, desc) in SHORTCUTS {
                        if !filter.is_empty()
                            && !key.to_lowercase().contains(filter)
                            && !desc.to_lowercase().contains(filter)
                        {
                            continue;
                        }
                        ui.label(
                            RichText::new(*key)
                                .monospace()
                                .strong()
                                .size(12.0)
                                .color(p.accent),
                        );
                        ui.label(RichText::new(*desc).size(12.5));
                        ui.end_row();
                    }
                });
        });
}
